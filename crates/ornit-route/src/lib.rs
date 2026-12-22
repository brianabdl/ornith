//! Ways to reach a server.
//!
//! Every function takes or returns a [`Transport`], a plain byte stream. That is
//! what lets a route chain them: the output of one stop is the input of the next.

mod cloudflare;
mod http_proxy;
mod websocket;

pub use cloudflare::{cloudflare, cloudflare_without_tls, ServiceToken};
pub use http_proxy::http_connect;

use std::io;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

pub trait Transport: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Transport for T {}
pub type BoxTransport = Box<dyn Transport>;

#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    #[error("could not find {0}")]
    UnknownHost(String),
    #[error("nothing is listening on {0}")]
    Refused(String),
    #[error("no answer from {0}")]
    Unreachable(String),
    #[error("the proxy refused the connection: {0}")]
    Proxy(String),
    #[error("{0} needs a Cloudflare sign-in")]
    CloudflareLogin(String),
    #[error("Cloudflare did not accept the service token for {0}")]
    CloudflareDenied(String),
    #[error("{0} is not set up as a Cloudflare Tunnel for SSH")]
    CloudflareNoTunnel(String),
    #[error("the secure connection to {0} failed: {1}")]
    Tls(String, String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Opens a direct TCP connection.
pub async fn tcp(host: &str, port: u16) -> Result<BoxTransport, RouteError> {
    let at = format!("{host} on port {port}");
    let addrs: Vec<_> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| RouteError::UnknownHost(host.into()))?
        .collect();
    if addrs.is_empty() {
        return Err(RouteError::UnknownHost(host.into()));
    }
    let stream = TcpStream::connect(&addrs[..]).await.map_err(|e| match e.kind() {
        io::ErrorKind::ConnectionRefused => RouteError::Refused(at),
        _ => RouteError::Unreachable(at),
    })?;
    stream.set_nodelay(true)?;
    Ok(Box::new(stream))
}

/// Asks a SOCKS5 proxy, reached over `proxy`, to connect to `host:port`.
/// The name is resolved by the proxy, not on this device.
pub async fn socks5(proxy: BoxTransport, host: &str, port: u16) -> Result<BoxTransport, RouteError> {
    tokio_socks::tcp::Socks5Stream::connect_with_socket(proxy, (host, port))
        .await
        .map(|s| Box::new(s) as BoxTransport)
        .map_err(|e| RouteError::Proxy(e.to_string()))
}
