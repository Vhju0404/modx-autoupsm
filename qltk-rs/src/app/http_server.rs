//! Zero-dependency async HTTP/1.1 + SSE server on 127.0.0.1:<ui_port>
//! Serves embedded `frontend/`, `/favicon.ico`, `GET /api/events` (SSE), and `POST /api/<Method>`.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::store::layout::{lookup_frontend_asset, APP_ICON_BYTES};
use super::App;

const MAX_BODY_BYTES: usize = 10 * 1024 * 1024;

#[derive(Deserialize, Default)]
struct RpcRequest {
    #[serde(default)]
    args: Vec<Value>,
}

#[derive(Serialize)]
struct RpcResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

pub async fn start_http_server(app: Arc<App>, preferred_port: u16) -> Result<u16, String> {
    let mut listener = None;
    let mut actual_port = preferred_port;
    for p in preferred_port..=preferred_port.saturating_add(20) {
        if let Ok(ln) = TcpListener::bind(("127.0.0.1", p)).await {
            listener = Some(ln);
            actual_port = p;
            break;
        }
    }
    let ln = listener.ok_or_else(|| format!("không thể mở cổng Web UI quanh 127.0.0.1:{}", preferred_port))?;
    *app.active_ui_port.lock().unwrap() = actual_port as i32;

    tokio::spawn(async move {
        while let Ok((stream, _)) = ln.accept().await {
            let _ = stream.set_nodelay(true);
            let app_c = app.clone();
            tokio::spawn(async move {
                let _ = handle_http_conn(stream, app_c).await;
            });
        }
    });
    Ok(actual_port)
}

async fn handle_http_conn(stream: TcpStream, app: Arc<App>) -> std::io::Result<()> {
    let mut reader = BufReader::with_capacity(8192, stream);
    let mut req_line = String::new();
    let n = tokio::time::timeout(Duration::from_secs(10), reader.read_line(&mut req_line))
        .await
        .unwrap_or(Ok(0))?;
    if n == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return Ok(());
    }
    let method = parts[0].to_string();
    let raw_target = parts[1];
    let path = raw_target.split('?').next().unwrap_or("/").to_string();

    let mut content_len: usize = 0;
    let mut is_chunked = false;
    loop {
        let mut hline = String::new();
        let hn = reader.read_line(&mut hline).await?;
        if hn == 0 || hline == "\r\n" || hline == "\n" {
            break;
        }
        if let Some((k, v)) = hline.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim();
            if kl == "content-length" {
                content_len = vt.parse::<usize>().unwrap_or(0);
            } else if kl == "transfer-encoding" && vt.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            }
        }
    }

    // 1. SSE Endpoint
    if path == "/api/events" {
        let mut stream = reader.into_inner();
        let hdr = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nX-Accel-Buffering: no\r\n\r\n";
        stream.write_all(hdr.as_bytes()).await?;
        if let Ok(init_json) = serde_json::to_string(&app.get_live_snapshot()) {
            stream
                .write_all(format!("event: state_update\ndata: {}\n\n", init_json).as_bytes())
                .await?;
            stream.flush().await?;
        }
        let mut rx = app.subscribe_sse();
        let mut keepalive = tokio::time::interval(Duration::from_secs(20));
        keepalive.tick().await;
        loop {
            tokio::select! {
                ev = rx.recv() => {
                    match ev {
                        Ok(msg) => {
                            if stream.write_all(format!("event: state_update\ndata: {}\n\n", msg).as_bytes()).await.is_err() {
                                break;
                            }
                            if stream.flush().await.is_err() { break; }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
                _ = keepalive.tick() => {
                    if stream.write_all(b": ping\n\n").await.is_err() { break; }
                    if stream.flush().await.is_err() { break; }
                }
            }
        }
        return Ok(());
    }

    // 2. RPC POST /api/<Method>
    if let Some(api_method_raw) = path.strip_prefix("/api/") {
        let api_method = percent_decode(api_method_raw);
        if method != "POST" {
            let mut stream = reader.into_inner();
            write_json_resp(&mut stream, 405, &RpcResponse { result: None, error: Some("chỉ hỗ trợ POST".into()) }).await?;
            return Ok(());
        }
        let body = if is_chunked {
            read_chunked_body(&mut reader, MAX_BODY_BYTES).await?
        } else {
            if content_len > MAX_BODY_BYTES {
                let mut stream = reader.into_inner();
                write_json_resp(&mut stream, 413, &RpcResponse { result: None, error: Some("payload quá lớn".into()) }).await?;
                return Ok(());
            }
            let mut buf = vec![0u8; content_len];
            if content_len > 0 {
                reader.read_exact(&mut buf).await?;
            }
            buf
        };
        let mut stream = reader.into_inner();
        let req: RpcRequest = if body.is_empty() {
            RpcRequest::default()
        } else {
            match serde_json::from_slice(&body) {
                Ok(r) => r,
                Err(e) => {
                    write_json_resp(&mut stream, 400, &RpcResponse { result: None, error: Some(format!("JSON đầu vào không hợp lệ: {}", e)) }).await?;
                    return Ok(());
                }
            }
        };
        match app.dispatch_api(&api_method, &req.args).await {
            Ok(res) => write_json_resp(&mut stream, 200, &RpcResponse { result: res, error: None }).await?,
            Err(e) => write_json_resp(&mut stream, 400, &RpcResponse { result: None, error: Some(e) }).await?,
        }
        return Ok(());
    }

    // 3. Favicon
    let mut stream = reader.into_inner();
    if path == "/favicon.ico" {
        if !APP_ICON_BYTES.is_empty() {
            write_raw_resp(&mut stream, 200, "image/x-icon", "public, max-age=3600", APP_ICON_BYTES).await?;
        } else {
            write_raw_resp(&mut stream, 404, "text/plain", "no-store", b"not found").await?;
        }
        return Ok(());
    }

    // 4. Embedded Frontend Static Assets
    let rel = path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if let Some((bytes, mime)) = lookup_frontend_asset(rel) {
        write_raw_resp(&mut stream, 200, mime, "no-cache", bytes).await?;
    } else {
        write_raw_resp(&mut stream, 404, "text/plain; charset=utf-8", "no-store", b"404 Not Found").await?;
    }
    Ok(())
}

async fn read_chunked_body(reader: &mut BufReader<TcpStream>, max_bytes: usize) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        if reader.read_line(&mut size_line).await? == 0 { break; }
        let hex_part = size_line.trim().split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(hex_part, 16).unwrap_or(0);
        if chunk_len == 0 {
            let mut end = String::new();
            let _ = reader.read_line(&mut end).await;
            break;
        }
        if out.len() + chunk_len > max_bytes {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "chunked body too large"));
        }
        let start = out.len();
        out.resize(start + chunk_len, 0);
        reader.read_exact(&mut out[start..]).await?;
        let mut crlf = [0u8; 2];
        let _ = reader.read_exact(&mut crlf).await;
    }
    Ok(out)
}

async fn write_json_resp(stream: &mut TcpStream, status: u16, resp: &RpcResponse) -> std::io::Result<()> {
    let body = serde_json::to_vec(resp).unwrap_or_else(|_| b"{}".to_vec());
    write_raw_resp(stream, status, "application/json; charset=utf-8", "no-store", &body).await
}

async fn write_raw_resp(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    cache_control: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let hdr = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nCache-Control: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status, reason, content_type, cache_control, body.len()
    );
    stream.write_all(hdr.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
