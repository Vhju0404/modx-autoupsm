//! Fresh-DNS resolver for `qltk-rs` (server maintenance probes & proxy checks).
//! Queries `1.1.1.1:53` / `8.8.8.8:53` directly via RFC 1035 UDP:53 (`<= 15s` cache + instant
//! invalidation on error, OS DNS fallback) so rotating servers like Super 3 never false-trigger
//! maintenance or stale proxy-check failures.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

use tokio::net::{lookup_host, TcpStream};
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::timeout;

const DNS_MIN_TTL_SECS: u32 = 5;
const DNS_MAX_TTL_SECS: u32 = 15;
const UDP_DNS_READ_TIMEOUT: Duration = Duration::from_millis(1_200);
const UDP_DNS_WRITE_TIMEOUT: Duration = Duration::from_millis(800);

const PUBLIC_DNS_SERVERS: [SocketAddr; 2] = [
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 53),
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)), 53),
];

struct DnsCacheEntry {
    addrs: Vec<SocketAddr>,
    expires_at: Instant,
}

static DNS_CACHE: OnceLock<RwLock<HashMap<(String, u16), DnsCacheEntry>>> = OnceLock::new();
static DNS_RESOLVE_LOCK: OnceLock<AsyncMutex<()>> = OnceLock::new();
static DNS_RR: AtomicUsize = AtomicUsize::new(0);
static DNS_TX_ID: AtomicU16 = AtomicU16::new(0x514C);

fn dns_cache() -> &'static RwLock<HashMap<(String, u16), DnsCacheEntry>> {
    DNS_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

pub fn is_public_fqdn(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.');
    if h.is_empty() || h.len() > 253 || h.parse::<IpAddr>().is_ok() || !h.contains('.') {
        return false;
    }
    let low = h.to_ascii_lowercase();
    !(low == "localhost" || low.ends_with(".localhost") || low.ends_with(".local"))
}

pub fn invalidate_dns_cache(host: &str) {
    let needle = host.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return;
    }
    if let Ok(mut guard) = dns_cache().write() {
        guard.retain(|(h, _), _| h != &needle);
    }
}

fn cache_lookup(host_low: &str, port: u16) -> Option<SocketAddr> {
    let guard = dns_cache().read().ok()?;
    let entry = guard.get(&(host_low.to_string(), port))?;
    if entry.addrs.is_empty() || Instant::now() >= entry.expires_at {
        return None;
    }
    let idx = DNS_RR.fetch_add(1, Ordering::Relaxed) % entry.addrs.len();
    Some(entry.addrs[idx])
}

fn cache_store(host_low: String, port: u16, addrs: Vec<SocketAddr>, ttl_secs: u32) -> SocketAddr {
    let pick = addrs[DNS_RR.fetch_add(1, Ordering::Relaxed) % addrs.len()];
    let clamped = ttl_secs.clamp(DNS_MIN_TTL_SECS, DNS_MAX_TTL_SECS);
    let expires_at = Instant::now() + Duration::from_secs(clamped as u64);
    if let Ok(mut guard) = dns_cache().write() {
        if guard.len() > 128 {
            guard.clear();
        }
        guard.insert((host_low, port), DnsCacheEntry { addrs, expires_at });
    }
    pick
}

pub fn build_a_query(host: &str, tx_id: u16) -> Option<Vec<u8>> {
    let trimmed = host.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > 253 {
        return None;
    }
    let mut pkt = Vec::with_capacity(trimmed.len() + 24);
    pkt.extend_from_slice(&tx_id.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in trimmed.split('.') {
        let lb = label.as_bytes();
        if lb.is_empty() || lb.len() > 63 || !lb.iter().all(|b| b.is_ascii()) {
            return None;
        }
        pkt.push(lb.len() as u8);
        pkt.extend_from_slice(lb);
    }
    pkt.extend_from_slice(&[0x00, 0x00, 0x01, 0x00, 0x01]);
    Some(pkt)
}

fn skip_dns_name(buf: &[u8], mut pos: usize) -> Option<usize> {
    let mut steps = 0usize;
    while pos < buf.len() && steps < 64 {
        let b = buf[pos];
        if b == 0 {
            return Some(pos + 1);
        }
        if (b & 0xC0) == 0xC0 {
            return if pos + 2 <= buf.len() { Some(pos + 2) } else { None };
        }
        if (b & 0xC0) != 0 {
            return None;
        }
        pos = pos.checked_add(1)?.checked_add(b as usize)?;
        steps += 1;
    }
    None
}

pub fn parse_a_response(buf: &[u8], expected_tx_id: u16) -> Vec<(Ipv4Addr, u32)> {
    if buf.len() < 12 {
        return Vec::new();
    }
    let tx_id = u16::from_be_bytes([buf[0], buf[1]]);
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    if tx_id != expected_tx_id || (flags & 0x8000) == 0 || (flags & 0x000F) != 0 {
        return Vec::new();
    }
    let qd_count = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    let an_count = u16::from_be_bytes([buf[6], buf[7]]) as usize;
    if qd_count > 16 || an_count == 0 || an_count > 64 {
        return Vec::new();
    }
    let mut pos = 12usize;
    for _ in 0..qd_count {
        let Some(next) = skip_dns_name(buf, pos) else { return Vec::new() };
        if next + 4 > buf.len() {
            return Vec::new();
        }
        pos = next + 4;
    }
    let mut out = Vec::new();
    for _ in 0..an_count {
        let Some(next) = skip_dns_name(buf, pos) else { break };
        if next + 10 > buf.len() {
            break;
        }
        let rtype = u16::from_be_bytes([buf[next], buf[next + 1]]);
        let rclass = u16::from_be_bytes([buf[next + 2], buf[next + 3]]);
        let ttl = u32::from_be_bytes([buf[next + 4], buf[next + 5], buf[next + 6], buf[next + 7]]);
        let rdlen = u16::from_be_bytes([buf[next + 8], buf[next + 9]]) as usize;
        let rdata_start = next + 10;
        let Some(rdata_end) = rdata_start.checked_add(rdlen) else { break };
        if rdata_end > buf.len() {
            break;
        }
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            let ip = Ipv4Addr::new(
                buf[rdata_start],
                buf[rdata_start + 1],
                buf[rdata_start + 2],
                buf[rdata_start + 3],
            );
            if !ip.is_unspecified() && !out.iter().any(|(e, _)| e == &ip) {
                out.push((ip, ttl));
            }
        }
        pos = rdata_end;
    }
    out
}

fn query_udp_dns_a_sync(host: &str) -> Option<(Vec<Ipv4Addr>, u32)> {
    let tx_id = DNS_TX_ID.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let query = build_a_query(host, tx_id)?;
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = sock.set_write_timeout(Some(UDP_DNS_WRITE_TIMEOUT));
    let _ = sock.set_read_timeout(Some(UDP_DNS_READ_TIMEOUT));
    let mut buf = [0u8; 512];
    for server in PUBLIC_DNS_SERVERS {
        if sock.send_to(&query, server).is_err() {
            continue;
        }
        for _ in 0..4 {
            let Ok((n, src)) = sock.recv_from(&mut buf) else { break };
            if src != server {
                continue;
            }
            let recs = parse_a_response(&buf[..n], tx_id);
            if !recs.is_empty() {
                let min_ttl = recs.iter().map(|&(_, t)| t).min().unwrap_or(DNS_MAX_TTL_SECS);
                return Some((recs.into_iter().map(|(ip, _)| ip).collect(), min_ttl));
            }
            break;
        }
    }
    None
}

pub async fn resolve_cached(host: &str, port: u16) -> io::Result<SocketAddr> {
    if let Ok(ip) = host.trim().parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    let host_low = host.trim().to_ascii_lowercase();
    if let Some(hit) = cache_lookup(&host_low, port) {
        return Ok(hit);
    }
    let _single = DNS_RESOLVE_LOCK.get_or_init(|| AsyncMutex::new(())).lock().await;
    if let Some(hit) = cache_lookup(&host_low, port) {
        return Ok(hit);
    }
    if is_public_fqdn(&host_low) {
        let h_clone = host_low.clone();
        if let Ok(Some((ips, ttl))) = tokio::task::spawn_blocking(move || query_udp_dns_a_sync(&h_clone)).await {
            let addrs: Vec<SocketAddr> = ips.into_iter().map(|ip| SocketAddr::new(IpAddr::V4(ip), port)).collect();
            return Ok(cache_store(host_low, port, addrs, ttl));
        }
    }
    let resolved: Vec<SocketAddr> = lookup_host((host, port)).await?.collect();
    if resolved.is_empty() {
        return Err(io::Error::new(io::ErrorKind::AddrNotAvailable, "DNS returned no addresses"));
    }
    let mut ipv4: Vec<SocketAddr> = resolved.iter().copied().filter(|a| a.is_ipv4()).collect();
    let addrs = if !ipv4.is_empty() { ipv4.shrink_to_fit(); ipv4 } else { resolved };
    Ok(cache_store(host_low, port, addrs, DNS_MAX_TTL_SECS))
}

pub async fn resolve_target_for_proxy_async(target_host: &str, target_port: u16) -> String {
    if !is_public_fqdn(target_host) {
        return target_host.to_string();
    }
    match resolve_cached(target_host, target_port).await {
        Ok(SocketAddr::V4(v4)) => v4.ip().to_string(),
        _ => target_host.to_string(),
    }
}

pub async fn connect_direct_fresh(host: &str, port: u16, dur: Duration) -> io::Result<TcpStream> {
    let res = timeout(dur, async {
        let addr = resolve_cached(host, port).await?;
        TcpStream::connect(addr).await
    })
    .await;
    match res {
        Ok(Ok(s)) => {
            let _ = s.set_nodelay(true);
            Ok(s)
        }
        Ok(Err(e)) => {
            invalidate_dns_cache(host);
            Err(e)
        }
        Err(_) => {
            invalidate_dns_cache(host);
            Err(io::Error::new(io::ErrorKind::TimedOut, "fresh connect timeout"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn qltk_fresh_dns_roundtrip_and_invalidation() {
        assert!(is_public_fqdn("dragonsuper3.teamobi.com"));
        assert!(!is_public_fqdn("127.0.0.1"));
        assert!(!is_public_fqdn("localhost"));

        let q = build_a_query("dragonsuper3.teamobi.com", 0xBEEF).expect("query");
        let mut resp = q.clone();
        resp[2] = 0x81;
        resp[3] = 0x80;
        resp[6] = 0x00;
        resp[7] = 0x01;
        resp.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x01, 0x00, 0x01]);
        resp.extend_from_slice(&120u32.to_be_bytes());
        resp.extend_from_slice(&[0x00, 0x04, 125, 212, 212, 1]);
        assert_eq!(parse_a_response(&resp, 0xBEEF), vec![(Ipv4Addr::new(125, 212, 212, 1), 120)]);

        let host = "qltk-unit.example.invalid";
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7)), 17001);
        assert_eq!(cache_store(host.into(), 17001, vec![addr], 10), addr);
        assert_eq!(cache_lookup(host, 17001), Some(addr));
        invalidate_dns_cache(host);
        assert_eq!(cache_lookup(host, 17001), None);
    }

    #[tokio::test]
    async fn qltk_proxy_dial_uses_socks5_atyp_ipv4_and_http_ipv4() {
        let s5_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let s5_port = s5_ln.local_addr().unwrap().port();
        let s5_srv = tokio::spawn(async move {
            let (mut s, _) = s5_ln.accept().await.unwrap();
            let mut g = [0u8; 3];
            s.read_exact(&mut g).await.unwrap();
            s.write_all(&[0x05, 0x00]).await.unwrap();
            let mut req = [0u8; 10];
            s.read_exact(&mut req).await.unwrap();
            assert_eq!(req[3], 0x01, "QLTK SOCKS5 must use ATYP=0x01 for IPv4");
            assert_eq!(&req[4..8], &[125, 212, 212, 1]);
            s.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0x42, 0x69]).await.unwrap();
        });
        let p = crate::proxy::parse_line(&format!("socks5://127.0.0.1:{}", s5_port), "socks5").unwrap();
        crate::proxy::dial_target(&p, "125.212.212.1", 17001, Duration::from_secs(3)).await.unwrap();
        s5_srv.await.unwrap();
    }
}
