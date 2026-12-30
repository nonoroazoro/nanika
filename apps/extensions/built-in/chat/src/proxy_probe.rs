use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const MAX_DISPLAY_PROXY_CHARS: usize = 256;

/// Normalized components of a validated proxy URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedProxy {
    pub normalized: String,
    pub scheme: &'static str,
    pub host: String,
    pub port: u16
}

/// Validates and parses a proxy address, applying standard scheme default ports.
pub fn validate_proxy_url(value: &str) -> Result<Option<ParsedProxy>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 2_048
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err("Proxy address must be a compact URL without whitespace.".into());
    }
    let (scheme, default_port, rest) = [
        ("http", "http://", 80u16),
        ("https", "https://", 443u16),
        ("socks5", "socks5://", 1080u16),
        ("socks5h", "socks5h://", 1080u16)
    ]
    .into_iter()
    .find_map(|(name, prefix_literal, port)| {
        let slice = trimmed.get(..prefix_literal.len())?;
        slice
            .eq_ignore_ascii_case(prefix_literal)
            .then(|| (name, port, &trimmed[prefix_literal.len()..]))
    })
    .ok_or_else(|| {
        "Proxy address must start with http://, https://, socks5://, or socks5h://.".to_owned()
    })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let mut at_parts = authority.split('@');
    let first = at_parts.next().unwrap_or("");
    let host_port = match (at_parts.next(), at_parts.next()) {
        (None, None) => first,
        (Some(_), Some(_)) => return Err("Proxy address authority contains multiple '@'.".into()),
        (Some(host_part), None) => {
            if first.is_empty() {
                return Err("Proxy address userinfo cannot be empty.".into());
            }
            host_part
        }
        (None, Some(_)) => unreachable!()
    };
    let (host, port_str) = if let Some(after_open) = host_port.strip_prefix('[') {
        let Some((ip_str, after_close)) = after_open.split_once(']') else {
            return Err("Proxy IPv6 host must end with ']'.".into());
        };
        if ip_str.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("Proxy IPv6 host is invalid.".into());
        }
        let port = match after_close {
            "" => None,
            suffix => Some(
                suffix
                    .strip_prefix(':')
                    .ok_or_else(|| "Proxy IPv6 host can only be followed by ':port'.".to_owned())?
            )
        };
        (ip_str, port)
    } else if let Some((host, port)) = host_port.split_once(':') {
        (host, Some(port))
    } else {
        (host_port, None)
    };
    if host.is_empty()
        || (!host_port.starts_with('[')
            && !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'%')))
    {
        return Err("Proxy address must include a valid hostname or IP address.".into());
    }
    let port = match port_str {
        None => default_port,
        Some(port) => {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err("Proxy port must be between 1 and 65535.".into());
            }
            port.parse::<std::num::NonZeroU16>()
                .map_err(|_| "Proxy port must be between 1 and 65535.".to_owned())?
                .get()
        }
    };
    Ok(Some(ParsedProxy {
        normalized: trimmed.to_owned(),
        scheme,
        host: host.to_owned(),
        port
    }))
}

/// Parses a validated proxy URL into `(host, port)`, applying standard scheme defaults.
pub fn parse_proxy_endpoint(proxy_url: &str) -> Option<(String, u16)> {
    validate_proxy_url(proxy_url)
        .ok()
        .flatten()
        .map(|parsed| (parsed.host, parsed.port))
}

/// Formats a proxy URL without userinfo or query/path fragments for error display.
pub fn display_proxy_endpoint(proxy_url: &str) -> String {
    let display = match validate_proxy_url(proxy_url) {
        Ok(Some(parsed)) => format!(
            "{}://{}",
            parsed.scheme,
            _format_endpoint(&parsed.host, parsed.port)
        ),
        _ => "configured proxy".to_owned()
    };
    let mut end = display.len();
    if display.chars().count() > MAX_DISPLAY_PROXY_CHARS {
        end = display
            .char_indices()
            .nth(MAX_DISPLAY_PROXY_CHARS)
            .map_or(display.len(), |(idx, _)| idx);
    }
    display[..end].to_owned()
}

/// Probes whether the configured proxy endpoint accepts TCP connections within `timeout`.
#[cfg(test)]
pub fn probe_proxy(proxy_url: &str, timeout: Duration) -> Result<u64, String> {
    probe_proxy_guarded(proxy_url, timeout, ())
}

/// Probes the configured proxy endpoint while retaining `guard` until DNS resolution finishes.
pub fn probe_proxy_guarded<G: Send + Sync + 'static>(
    proxy_url: &str,
    timeout: Duration,
    guard: G
) -> Result<u64, String> {
    let Some((host, port)) = parse_proxy_endpoint(proxy_url) else {
        return Err("Invalid proxy address.".to_owned());
    };
    let display_target = _format_endpoint(&host, port);
    let started = Instant::now();
    let guard = Arc::new(guard);
    let addrs = _resolve_with_timeout(&host, port, &display_target, timeout, Arc::clone(&guard))?;
    let mut last_error = None;
    for (index, addr) in addrs.iter().enumerate() {
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            return Err(format!("{display_target}: connection timed out"));
        }
        let remaining = timeout.saturating_sub(elapsed);
        let remaining_attempts = u32::try_from(addrs.len() - index).unwrap_or(1).max(1);
        let attempt_timeout = (remaining / remaining_attempts)
            .max(Duration::from_millis(200))
            .min(remaining);
        match TcpStream::connect_timeout(addr, attempt_timeout) {
            Ok(_) => {
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                return Ok(elapsed_ms);
            }
            Err(error) => last_error = Some(error)
        }
    }
    match last_error {
        Some(error) => Err(format!("{display_target}: {error}")),
        None => Err(format!("{display_target}: proxy connection failed"))
    }
}

fn _resolve_with_timeout<G: Send + Sync + 'static>(
    host: &str,
    port: u16,
    display_target: &str,
    timeout: Duration,
    guard: Arc<G>
) -> Result<Vec<SocketAddr>, String> {
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let lookup_host = host.to_owned();
    let target_label = display_target.to_owned();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("chat-proxy-dns".into())
        .spawn(move || {
            let _guard = guard;
            let result = (lookup_host.as_str(), port)
                .to_socket_addrs()
                .map(|iter| iter.collect::<Vec<_>>())
                .map_err(|error| format!("{target_label}: {error}"));
            let _ = tx.send(result);
        })
        .map_err(|error| format!("{display_target}: {error}"))?;
    let addrs = rx.recv_timeout(timeout).map_err(|error| match error {
        mpsc::RecvTimeoutError::Timeout => format!("{display_target}: connection timed out"),
        mpsc::RecvTimeoutError::Disconnected => {
            format!("{display_target}: could not resolve proxy host")
        }
    })??;
    if addrs.is_empty() {
        return Err(format!("{display_target}: could not resolve proxy host"));
    }
    Ok(addrs)
}

/// Returns `true` when an agent failure string suggests a transport or proxy connectivity problem.
pub fn looks_like_network_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("econnrefused")
        || lower.contains("connection refused")
        || lower.contains("proxy")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("failed to connect")
        || lower.contains("network")
        || lower.contains("enotfound")
        || lower.contains("econnreset")
        || lower.contains("connection reset")
        || lower.contains("dns")
        || lower.contains("unreachable")
}

fn _format_endpoint(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn parse_proxy_endpoint_handles_schemes_userinfo_and_ipv6() {
        assert_eq!(
            parse_proxy_endpoint("http://127.0.0.1:8888"),
            Some(("127.0.0.1".to_owned(), 8888))
        );
        assert_eq!(
            parse_proxy_endpoint("https://user:pass@proxy.example.com/"),
            Some(("proxy.example.com".to_owned(), 443))
        );
        assert_eq!(
            parse_proxy_endpoint("socks5://127.0.0.1"),
            Some(("127.0.0.1".to_owned(), 1080))
        );
        assert_eq!(
            parse_proxy_endpoint("socks5h://[::1]:7890"),
            Some(("::1".to_owned(), 7890))
        );
        assert_eq!(parse_proxy_endpoint("ftp://127.0.0.1:21"), None);
    }

    #[test]
    fn probe_proxy_distinguishes_open_and_closed_loopback_listeners() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let ok = probe_proxy(&format!("http://{addr}"), Duration::from_secs(1));
        assert!(ok.is_ok());

        drop(listener);
        // Reserve the port without listening so parallel tests cannot claim it.
        let closed =
            socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
        closed
            .bind(&SocketAddr::from(([127, 0, 0, 1], 0)).into())
            .unwrap();
        let closed_addr = closed.local_addr().unwrap().as_socket().unwrap();
        let err = probe_proxy(&format!("http://{closed_addr}"), Duration::from_millis(400));
        assert!(err.is_err());
    }

    #[test]
    fn looks_like_network_error_identifies_proxy_and_connectivity_failures() {
        assert!(looks_like_network_error(
            "API Error: Connection refused (ECONNREFUSED)"
        ));
        assert!(!looks_like_network_error(
            "unknown model key MODEL_PLACEHOLDER_M532: model not found"
        ));
        assert!(!looks_like_network_error("Please enter a shorter prompt."));
    }

    #[test]
    fn display_proxy_endpoint_strips_credentials_and_clamps_long_hosts() {
        assert_eq!(
            display_proxy_endpoint("HTTP://alice:s3cr3t@127.0.0.1:8888/connect?foo=bar"),
            "http://127.0.0.1:8888"
        );
        assert_eq!(
            display_proxy_endpoint("socks5h://[::1]:7890"),
            "socks5h://[::1]:7890"
        );
        let long_host = "a".repeat(300);
        let formatted = display_proxy_endpoint(&format!("http://{long_host}:8080"));
        assert_eq!(formatted.chars().count(), MAX_DISPLAY_PROXY_CHARS);
        assert!(!formatted.contains("alice"));
    }
}
