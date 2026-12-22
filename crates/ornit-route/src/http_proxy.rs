use crate::{BoxTransport, RouteError};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MAX_RESPONSE: usize = 8 * 1024;

/// Asks an HTTP proxy, reached over `proxy`, to open a tunnel to `host:port`.
pub async fn http_connect(
    mut proxy: BoxTransport,
    host: &str,
    port: u16,
) -> Result<BoxTransport, RouteError> {
    if host.is_empty() || host.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err(RouteError::UnknownHost(host.into()));
    }
    let target = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    proxy
        .write_all(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n").as_bytes())
        .await?;
    proxy.flush().await?;

    // One byte at a time, so nothing the server says after the headers is lost.
    let mut head = Vec::with_capacity(256);
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() == MAX_RESPONSE {
            return Err(RouteError::Proxy("its answer was too long".into()));
        }
        head.push(proxy.read_u8().await?);
    }

    let head = String::from_utf8_lossy(&head);
    let status = head.lines().next().unwrap_or_default();
    match status.split_whitespace().nth(1) {
        Some(code) if code.len() == 3 && code.starts_with('2') => Ok(proxy),
        _ => Err(RouteError::Proxy(status.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn answer(reply: &'static [u8]) -> Result<BoxTransport, RouteError> {
        let (ours, mut theirs) = tokio::io::duplex(1024);
        tokio::spawn(async move {
            let mut buf = [0; 512];
            let n = theirs.read(&mut buf).await.unwrap();
            assert!(buf[..n].starts_with(b"CONNECT db:22 HTTP/1.1\r\n"));
            theirs.write_all(reply).await.unwrap();
        });
        http_connect(Box::new(ours), "db", 22).await
    }

    #[tokio::test]
    async fn keeps_bytes_sent_right_after_the_headers() {
        let mut s = answer(b"HTTP/1.1 200 OK\r\n\r\nSSH-2.0-x").await.unwrap();
        let mut rest = String::new();
        s.read_to_string(&mut rest).await.unwrap();
        assert_eq!(rest, "SSH-2.0-x");
    }

    #[tokio::test]
    async fn reports_a_refusal() {
        let e = answer(b"HTTP/1.1 403 Forbidden\r\n\r\n").await.err().unwrap();
        assert!(e.to_string().contains("403 Forbidden"));
    }

    #[tokio::test]
    async fn rejects_header_injection() {
        let (ours, _theirs) = tokio::io::duplex(64);
        assert!(http_connect(Box::new(ours), "a\r\nX: 1", 22).await.is_err());
    }
}
