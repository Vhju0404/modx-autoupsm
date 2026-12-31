//! Native Win32 WinHTTP client (winhttp.dll): zero OpenSSL/rustls dependency,
//! supports TLS 1.2/1.3 natively from Windows Server 2012 R2 through Windows 11.

use std::ffi::c_void;
use std::ptr;

#[cfg(windows)]
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        psz_agent_w: *const u16,
        dw_access_type: u32,
        psz_proxy_w: *const u16,
        psz_proxy_bypass_w: *const u16,
        dw_flags: u32,
    ) -> *mut c_void;
    fn WinHttpSetTimeouts(
        h_internet: *mut c_void,
        n_resolve_timeout: i32,
        n_connect_timeout: i32,
        n_send_timeout: i32,
        n_receive_timeout: i32,
    ) -> i32;
    fn WinHttpConnect(
        h_session: *mut c_void,
        pswz_server_name: *const u16,
        n_server_port: u16,
        dw_reserved: u32,
    ) -> *mut c_void;
    fn WinHttpOpenRequest(
        h_connect: *mut c_void,
        pwsz_verb: *const u16,
        pwsz_object_name: *const u16,
        pwsz_version: *const u16,
        pwsz_referrer: *const u16,
        ppwsz_accept_types: *const *const u16,
        dw_flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        h_request: *mut c_void,
        lpsz_headers: *const u16,
        dw_headers_length: u32,
        lp_optional: *const c_void,
        dw_optional_length: u32,
        dw_total_length: u32,
        dw_context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(h_request: *mut c_void, lp_reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        h_request: *mut c_void,
        dw_info_level: u32,
        pwsz_name: *const u16,
        lp_buffer: *mut c_void,
        lpdw_buffer_length: *mut u32,
        lpdw_index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(h_request: *mut c_void, lpdw_number_of_bytes_available: *mut u32) -> i32;
    fn WinHttpReadData(
        h_request: *mut c_void,
        lp_buffer: *mut c_void,
        dw_number_of_bytes_to_read: u32,
        lpdw_number_of_bytes_read: *mut u32,
    ) -> i32;
    fn WinHttpCloseHandle(h_internet: *mut c_void) -> i32;
    fn WinHttpSetOption(
        h_internet: *mut c_void,
        dw_option: u32,
        lp_buffer: *const c_void,
        dw_buffer_length: u32,
    ) -> i32;
}

#[cfg(windows)]
extern "system" {
    fn GetLastError() -> u32;
}

const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_CUSTOM: u32 = 65535;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const WINHTTP_OPTION_SECURE_PROTOCOLS: u32 = 84;
const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2: u32 = 0x0000_0800;
const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3: u32 = 0x0000_2000;

struct WinHttpHandle(*mut c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        #[cfg(windows)]
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct ParsedUrl {
    pub is_https: bool,
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
    pub origin: String,
}

pub fn parse_url(raw: &str) -> Result<ParsedUrl, String> {
    let trimmed = raw.trim();
    let (is_https, rest, def_port) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r, 443u16)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r, 80u16)
    } else {
        return Err("URL phải bắt đầu bằng http:// hoặc https://".into());
    };
    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.trim().is_empty() {
        return Err("Thiếu tên miền trong URL".into());
    }
    let (host, port) = if let Some(colon) = authority.rfind(':') {
        let h = &authority[..colon];
        let p_str = &authority[colon + 1..];
        if let Ok(p) = p_str.parse::<u16>() {
            (h.to_string(), p)
        } else {
            (authority.to_string(), def_port)
        }
    } else {
        (authority.to_string(), def_port)
    };
    let scheme = if is_https { "https" } else { "http" };
    let origin = format!("{}://{}", scheme, authority);
    Ok(ParsedUrl {
        is_https,
        host,
        port,
        path_and_query,
        origin,
    })
}

pub struct HttpResponse {
    pub status_code: u16,
    pub body: Vec<u8>,
    pub sample_id: String,
}

pub fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3 / 2);
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn http_request(
    method: &str,
    raw_url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    timeout_ms: i32,
    max_resp_bytes: usize,
) -> Result<HttpResponse, String> {
    let parsed = parse_url(raw_url)?;

    #[cfg(not(windows))]
    {
        let _ = (method, headers, body, timeout_ms, max_resp_bytes, parsed);
        return Err("WinHTTP chỉ hỗ trợ trên Windows".into());
    }

    #[cfg(windows)]
    unsafe {
        let custom_ua = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty());
        let ua = to_wide_null(custom_ua.unwrap_or("ModX-HTeam-Auto/3.0"));
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err(format!("WinHttpOpen lỗi: {}", GetLastError()));
        }
        let _sess_guard = WinHttpHandle(h_session);
        let t = timeout_ms.max(1000);
        WinHttpSetTimeouts(h_session, t, t, t, t);

        // Enable TLS 1.2 + 1.3 (fallback to TLS 1.2 alone if Win 2012 R2 rejects TLS 1.3 flag)
        let mut protos = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        if WinHttpSetOption(
            h_session,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            &protos as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        ) == 0
        {
            protos = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
            let _ = WinHttpSetOption(
                h_session,
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                &protos as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }

        let w_host = to_wide_null(&parsed.host);
        let h_connect = WinHttpConnect(h_session, w_host.as_ptr(), parsed.port, 0);
        if h_connect.is_null() {
            return Err(format!("WinHttpConnect lỗi: {}", GetLastError()));
        }
        let _conn_guard = WinHttpHandle(h_connect);

        let w_method = to_wide_null(method);
        let w_path = to_wide_null(&parsed.path_and_query);
        let flags = if parsed.is_https { WINHTTP_FLAG_SECURE } else { 0 };
        let h_req = WinHttpOpenRequest(
            h_connect,
            w_method.as_ptr(),
            w_path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            flags,
        );
        if h_req.is_null() {
            return Err(format!("WinHttpOpenRequest lỗi: {}", GetLastError()));
        }
        let _req_guard = WinHttpHandle(h_req);

        let mut hdr_str = String::new();
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("user-agent") {
                continue;
            }
            hdr_str.push_str(k);
            hdr_str.push_str(": ");
            hdr_str.push_str(v);
            hdr_str.push_str("\r\n");
        }
        let w_hdrs = to_wide_null(&hdr_str);
        let (hdr_ptr, hdr_len) = if hdr_str.is_empty() {
            (ptr::null(), 0u32)
        } else {
            (w_hdrs.as_ptr(), (w_hdrs.len() - 1) as u32)
        };
        let (body_ptr, body_len) = if body.is_empty() {
            (ptr::null(), 0u32)
        } else {
            (body.as_ptr() as *const c_void, body.len() as u32)
        };

        if WinHttpSendRequest(h_req, hdr_ptr, hdr_len, body_ptr, body_len, body_len, 0) == 0 {
            return Err(format_winhttp_err(GetLastError()));
        }
        if WinHttpReceiveResponse(h_req, ptr::null_mut()) == 0 {
            return Err(format_winhttp_err(GetLastError()));
        }

        let mut status_code: u32 = 0;
        let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            &mut status_code as *mut u32 as *mut c_void,
            &mut status_size,
            ptr::null_mut(),
        );

        let sample_id = query_custom_header_utf8(h_req, "X-Sample-Id");

        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 {
                break;
            }
            if avail == 0 {
                break;
            }
            let remaining = max_resp_bytes.saturating_sub(out.len());
            if remaining == 0 {
                break;
            }
            let to_read = (avail as usize).min(remaining).min(16384);
            let mut buf = vec![0u8; to_read];
            let mut read_n: u32 = 0;
            if WinHttpReadData(
                h_req,
                buf.as_mut_ptr() as *mut c_void,
                to_read as u32,
                &mut read_n,
            ) == 0
                || read_n == 0
            {
                break;
            }
            out.extend_from_slice(&buf[..read_n as usize]);
        }

        Ok(HttpResponse {
            status_code: status_code as u16,
            body: out,
            sample_id,
        })
    }
}

#[cfg(windows)]
unsafe fn query_custom_header_utf8(h_req: *mut c_void, name: &str) -> String {
    let w_name = to_wide_null(name);
    let mut wide_buf = [0u16; 128];
    let mut byte_len: u32 = (wide_buf.len() * std::mem::size_of::<u16>()) as u32;
    if WinHttpQueryHeaders(
        h_req,
        WINHTTP_QUERY_CUSTOM,
        w_name.as_ptr(),
        wide_buf.as_mut_ptr() as *mut c_void,
        &mut byte_len,
        ptr::null_mut(),
    ) == 0
    {
        return String::new();
    }
    let u16_len = (byte_len as usize / 2).min(wide_buf.len());
    String::from_utf16_lossy(&wide_buf[..u16_len])
        .trim_end_matches('\0')
        .trim()
        .to_string()
}

#[cfg(windows)]
fn format_winhttp_err(code: u32) -> String {
    match code {
        12002 => "Quá thời gian kết nối (timeout)".into(),
        12007 => "Không tìm thấy tên miền máy chủ (DNS)".into(),
        12029 => "Máy chủ từ chối kết nối".into(),
        12175 => "Lỗi chứng chỉ bảo mật TLS/SSL".into(),
        _ => format!("Lỗi mạng WinHTTP ({})", code),
    }
}
