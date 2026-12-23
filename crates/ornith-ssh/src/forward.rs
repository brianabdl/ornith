//! Port forwards over a signed-in connection: local, remote and SOCKS.

use crate::Error;
use crate::connect::Connection;
use russh::Channel;
use russh::client::Msg;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// What a forward does with the connections it receives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Listens here and connects from the server to `host:port`.
    Local { host: String, port: u16 },
    /// Listens on the server and connects from here to `host:port`.
    Remote { host: String, port: u16 },
    /// Listens here as a SOCKS5 proxy whose connections leave from the server.
    Socks,
}

/// A running forward. It stops when dropped or when `stop` is called.
pub struct Forward {
    /// Where it listens: here for local and SOCKS forwards, on the server for remote ones.
    pub listening: SocketAddr,
    task: Option<JoinHandle<()>>,
    remote: Option<(crate::connect::Remote, Target, String, u32)>,
}

impl Forward {
    pub async fn stop(mut self) {
        if let Some((routes, handle, address, port)) = self.remote.take() {
            routes.lock().unwrap().remove(&port);
            let _ = handle.cancel_tcpip_forward(address, port).await;
        }
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
        if let Some((routes, _, _, port)) = &self.remote {
            routes.lock().unwrap().remove(port);
        }
    }
}

/// Starts a forward listening on `bind`. Port 0 picks a free port; `listening` says
/// which. Ornith's default address is `127.0.0.1`, so nothing else on the network can
/// use the forward unless the user asks for that.
pub async fn forward(connection: &Connection, kind: Kind, bind: SocketAddr) -> Result<Forward, Error> {
    match kind {
        Kind::Remote { host, port } => {
            let handle = connection.target.clone();
            let address = bind.ip().to_string();
            let asked = u32::from(bind.port());
            let given = handle
                .tcpip_forward(address.clone(), asked)
                .await
                .map_err(|e| match e {
                    russh::Error::RequestDenied => {
                        Error::ForwardRefused(format!("port {} on the server", bind.port()))
                    }
                    e => e.into(),
                })?;
            let given = if asked == 0 { given } else { asked };
            connection.remote.lock().unwrap().insert(given, (host, port));
            Ok(Forward {
                listening: SocketAddr::new(bind.ip(), given as u16),
                task: None,
                remote: Some((connection.remote.clone(), handle, address, given)),
            })
        }
        kind => {
            let listener = TcpListener::bind(bind)
                .await
                .map_err(|e| Error::ForwardRefused(format!("{bind} here: {e}")))?;
            let listening = listener.local_addr()?;
            let handle = connection.target.clone();
            let task = tokio::spawn(async move {
                while let Ok((client, from)) = listener.accept().await {
                    let (handle, kind) = (handle.clone(), kind.clone());
                    tokio::spawn(async move {
                        let _ = match kind {
                            Kind::Local { host, port } => local(&handle, client, from, &host, port).await,
                            _ => socks(&handle, client, from).await,
                        };
                    });
                }
            });
            Ok(Forward {
                listening,
                task: Some(task),
                remote: None,
            })
        }
    }
}

type Target = std::sync::Arc<russh::client::Handle<crate::connect::Guard>>;

async fn open(
    handle: &Target,
    host: &str,
    port: u16,
    from: SocketAddr,
) -> Result<Channel<Msg>, russh::Error> {
    handle
        .channel_open_direct_tcpip(host, port.into(), from.ip().to_string(), from.port().into())
        .await
}

async fn local(
    handle: &Target,
    mut client: TcpStream,
    from: SocketAddr,
    host: &str,
    port: u16,
) -> Result<(), Error> {
    client.set_nodelay(true)?;
    let mut far = open(handle, host, port, from).await?.into_stream();
    copy_bidirectional(&mut client, &mut far).await?;
    Ok(())
}

/// A connection that arrived on a remote forward: carries it to `host:port` here.
pub(crate) async fn deliver(channel: Channel<Msg>, host: String, port: u16) {
    let mut far = channel.into_stream();
    if let Ok(mut near) = TcpStream::connect((host.as_str(), port)).await {
        let _ = near.set_nodelay(true);
        let _ = copy_bidirectional(&mut near, &mut far).await;
    }
}

/// Serves one SOCKS5 client (RFC 1928): no sign-in, CONNECT only.
async fn socks(handle: &Target, mut client: TcpStream, from: SocketAddr) -> Result<(), Error> {
    client.set_nodelay(true)?;
    let (host, port) = match socks_request(&mut client).await? {
        Some(asked) => asked,
        None => return Ok(()),
    };
    match open(handle, &host, port, from).await {
        Ok(channel) => {
            // Success, bound to 0.0.0.0:0: the client does not need the real address.
            client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
            let mut far = channel.into_stream();
            copy_bidirectional(&mut client, &mut far).await?;
        }
        // Host unreachable.
        Err(_) => client.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).await?,
    }
    Ok(())
}

/// Reads the greeting and the request. Answers and returns `None` for anything this
/// proxy does not do.
async fn socks_request<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut S,
) -> Result<Option<(String, u16)>, Error> {
    let mut head = [0; 2];
    client.read_exact(&mut head).await?;
    let mut methods = vec![0; head[1].into()];
    client.read_exact(&mut methods).await?;
    if head[0] != 5 || !methods.contains(&0) {
        client.write_all(&[5, 0xff]).await?;
        return Ok(None);
    }
    client.write_all(&[5, 0]).await?;

    let mut request = [0; 4];
    client.read_exact(&mut request).await?;
    let host = match request[3] {
        1 => {
            let mut ip = [0; 4];
            client.read_exact(&mut ip).await?;
            IpAddr::from(Ipv4Addr::from(ip)).to_string()
        }
        4 => {
            let mut ip = [0; 16];
            client.read_exact(&mut ip).await?;
            IpAddr::from(Ipv6Addr::from(ip)).to_string()
        }
        3 => {
            let mut name = vec![0; client.read_u8().await?.into()];
            client.read_exact(&mut name).await?;
            String::from_utf8_lossy(&name).into_owned()
        }
        _ => {
            client.write_all(&[5, 8, 0, 1, 0, 0, 0, 0, 0, 0]).await?; // address type not supported
            return Ok(None);
        }
    };
    let port = client.read_u16().await?;
    if request[1] != 1 {
        client.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]).await?; // command not supported
        return Ok(None);
    }
    Ok(Some((host, port)))
}
