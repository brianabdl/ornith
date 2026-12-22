//! Reaches SSH behind a Cloudflare Tunnel without the `cloudflared` tool.
//!
//! The tunnel's public hostname accepts a WebSocket and carries raw SSH bytes in
//! binary messages. A hostname protected by Cloudflare Access also wants a sign-in,
//! which for unattended devices is a service token sent as two headers.

use crate::websocket::WebSocketBytes;
use crate::{BoxTransport, RouteError};
use std::fmt;
use std::sync::Arc;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::{self, ClientConfig, RootCertStore, pki_types::ServerName};
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderMap, HeaderValue, StatusCode, header};

#[derive(Clone)]
pub struct ServiceToken {
    pub id: String,
    pub secret: String,
}

impl fmt::Debug for ServiceToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServiceToken")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Opens the tunnel at `hostname` over `stream`, a connection to its port 443.
pub async fn cloudflare(
    stream: BoxTransport,
    hostname: &str,
    token: Option<&ServiceToken>,
) -> Result<BoxTransport, RouteError> {
    let failed = |e: String| RouteError::Tls(hostname.into(), e);
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| failed(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];

    let name =
        ServerName::try_from(hostname.to_owned()).map_err(|_| RouteError::UnknownHost(hostname.into()))?;
    let tls = TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await
        .map_err(|e| failed(e.to_string()))?;
    handshake(Box::new(tls), "wss", hostname, token).await
}

/// The same exchange without TLS, for tests against a local stand-in.
#[doc(hidden)]
pub async fn cloudflare_without_tls(
    stream: BoxTransport,
    hostname: &str,
    token: Option<&ServiceToken>,
) -> Result<BoxTransport, RouteError> {
    handshake(stream, "ws", hostname, token).await
}

async fn handshake(
    stream: BoxTransport,
    scheme: &str,
    hostname: &str,
    token: Option<&ServiceToken>,
) -> Result<BoxTransport, RouteError> {
    let mut request = format!("{scheme}://{hostname}/")
        .into_client_request()
        .map_err(|_| RouteError::UnknownHost(hostname.into()))?;
    if let Some(token) = token {
        for (name, value) in [
            ("cf-access-client-id", &token.id),
            ("cf-access-client-secret", &token.secret),
        ] {
            let mut value = HeaderValue::from_str(value.trim())
                .map_err(|_| RouteError::CloudflareDenied(hostname.into()))?;
            value.set_sensitive(true);
            request.headers_mut().insert(name, value);
        }
    }

    match tokio_tungstenite::client_async(request, stream).await {
        Ok((socket, _)) => Ok(Box::new(WebSocketBytes::new(socket))),
        Err(WsError::Http(answer)) => Err(explain(
            answer.status(),
            answer.headers(),
            hostname,
            token.is_some(),
        )),
        Err(WsError::Io(e)) => Err(e.into()),
        Err(e) => Err(RouteError::Tls(hostname.into(), e.to_string())),
    }
}

fn explain(status: StatusCode, headers: &HeaderMap, hostname: &str, had_token: bool) -> RouteError {
    let to_login = headers
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|l| l.contains("/cdn-cgi/access/login"));
    let refused = matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN);
    match (to_login || refused, had_token) {
        (true, true) => RouteError::CloudflareDenied(hostname.into()),
        (true, false) => RouteError::CloudflareLogin(hostname.into()),
        _ => RouteError::CloudflareNoTunnel(hostname.into()),
    }
}
