use crate::{Auth, Endpoint, Error, Route, Secret, Stop, TrustStore};
use ornith_route::BoxTransport;
use russh::client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::PublicKeyOrCertificate;
use russh::keys::ssh_key::{Algorithm, HashAlg, PublicKey};
use russh::keys::{PrivateKey, PrivateKeyWithHashAlg, agent::client::AgentClient, load_secret_key};
use russh::{Disconnect, MethodKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STOP_TIMEOUT: Duration = Duration::from_secs(12);

/// Told after each stop on the way, in order. The last one is the server itself.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub stop: usize,
    pub took: Duration,
}

/// A signed-in connection. Jump hosts on the way stay open as long as it does.
pub struct Connection {
    pub(crate) target: Arc<Handle<Guard>>,
    jumps: Vec<Handle<Guard>>,
    /// Where connections that arrive on a remote forward go, by the port on the server.
    pub(crate) remote: Remote,
}

/// Remote forwards: port on the server, and the host and port to connect to here.
pub(crate) type Remote = Arc<Mutex<HashMap<u32, (String, u16)>>>;

impl Connection {
    pub async fn close(&self) {
        for handle in std::iter::once(&*self.target).chain(self.jumps.iter().rev()) {
            let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
        }
    }
}

/// How to open the next connection, given everything already behind us.
enum Via {
    Direct,
    Socks5(BoxTransport),
    HttpProxy(BoxTransport),
    /// The tunnel itself decides where it ends, so there is nothing left to ask for.
    Tunnel(BoxTransport),
    Jump,
}

/// Follows `route` to its server and signs in.
/// On failure, also says which stop did not work.
pub async fn connect(
    route: &Route,
    trust: &Arc<TrustStore>,
    mut progress: impl FnMut(Progress),
) -> Result<Connection, (usize, Error)> {
    let (via, jumps) = walk(&route.stops, trust, &mut progress).await?;

    let started = Instant::now();
    let last = route.stops.len();
    let server = &route.target;
    let remote = Remote::default();
    let target = async {
        let stream = open(via, &jumps, &server.host, server.port).await?;
        sign_in(stream, server, trust, remote.clone()).await
    };
    let target = limit(target, &server.name).await.map_err(|e| (last, e))?;
    progress(Progress {
        stop: last,
        took: started.elapsed(),
    });
    Ok(Connection {
        target: Arc::new(target),
        jumps,
        remote,
    })
}

/// Reaches each stop in turn, ready to open the connection beyond the last one.
async fn walk(
    stops: &[Stop],
    trust: &Arc<TrustStore>,
    progress: &mut impl FnMut(Progress),
) -> Result<(Via, Vec<Handle<Guard>>), (usize, Error)> {
    let mut via = Via::Direct;
    let mut jumps: Vec<Handle<Guard>> = vec![];

    for (i, stop) in stops.iter().enumerate() {
        let started = Instant::now();
        let next = async {
            Ok(match stop {
                Stop::Socks5 { host, port } => Via::Socks5(open(via, &jumps, host, *port).await?),
                Stop::HttpProxy { host, port } => Via::HttpProxy(open(via, &jumps, host, *port).await?),
                Stop::Cloudflare { hostname, token } => {
                    let stream = open(via, &jumps, hostname, 443).await?;
                    Via::Tunnel(ornith_route::cloudflare(stream, hostname, token.as_ref()).await?)
                }
                Stop::LocalTunnel { port, token } => {
                    let stream = open(via, &jumps, "127.0.0.1", *port).await?;
                    Via::Tunnel(
                        ornith_route::cloudflare_without_tls(stream, "localhost", token.as_ref()).await?,
                    )
                }
                Stop::Jump(server) => {
                    let stream = open(via, &jumps, &server.host, server.port).await?;
                    jumps.push(sign_in(stream, server, trust, Remote::default()).await?);
                    Via::Jump
                }
            })
        };
        via = limit(next, stop.name()).await.map_err(|e| (i, e))?;
        progress(Progress {
            stop: i,
            took: started.elapsed(),
        });
    }
    Ok((via, jumps))
}

/// Reaches the first `count` stops of `route` and lets go: tests part of a route
/// without signing in to the server at its end.
pub async fn test_stops(
    route: &Route,
    count: usize,
    trust: &Arc<TrustStore>,
    mut progress: impl FnMut(Progress),
) -> Result<(), (usize, Error)> {
    let stops = &route.stops[..count.min(route.stops.len())];
    let (_, jumps) = walk(stops, trust, &mut progress).await?;
    for handle in jumps.iter().rev() {
        let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
    }
    Ok(())
}

impl Stop {
    fn name(&self) -> &str {
        match self {
            Stop::Jump(server) => &server.name,
            Stop::Socks5 { host, .. } | Stop::HttpProxy { host, .. } => host,
            Stop::Cloudflare { hostname, .. } => hostname,
            Stop::LocalTunnel { .. } => "local tunnel",
        }
    }
}

async fn limit<T>(work: impl Future<Output = Result<T, Error>>, name: &str) -> Result<T, Error> {
    tokio::time::timeout(STOP_TIMEOUT, work)
        .await
        .unwrap_or_else(|_| Err(Error::Timeout(name.into())))
}

async fn open(via: Via, jumps: &[Handle<Guard>], host: &str, port: u16) -> Result<BoxTransport, Error> {
    Ok(match (via, jumps.last()) {
        (Via::Socks5(proxy), _) => ornith_route::socks5(proxy, host, port).await?,
        (Via::HttpProxy(proxy), _) => ornith_route::http_connect(proxy, host, port).await?,
        (Via::Tunnel(stream), _) => stream,
        (Via::Jump, Some(jump)) => {
            let channel = jump
                .channel_open_direct_tcpip(host, port.into(), "127.0.0.1", 0)
                .await;
            let channel = channel.map_err(|e| match e {
                russh::Error::ChannelOpenFailure(_) => {
                    ornith_route::RouteError::Unreachable(format!("{host} on port {port}")).into()
                }
                e => Error::from(e),
            })?;
            Box::new(channel.into_stream())
        }
        (Via::Direct | Via::Jump, _) => ornith_route::tcp(host, port).await?,
    })
}

/// Stops the connection unless the server proves it is the one the user trusts.
pub(crate) struct Guard {
    host: String,
    port: u16,
    trusted: Vec<PublicKey>,
    verdict: Arc<Mutex<Option<Error>>>,
    remote: Remote,
}

fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

impl client::Handler for Guard {
    type Error = Error;

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        _connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Error> {
        let to = self.remote.lock().unwrap().get(&connected_port).cloned();
        match to {
            Some((host, port)) => {
                reply.accept().await;
                tokio::spawn(crate::forward::deliver(channel, host, port));
            }
            None => {
                reply
                    .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                    .await
            }
        }
        Ok(())
    }

    async fn check_server_key(&mut self, shown: &PublicKeyOrCertificate) -> Result<bool, Error> {
        let shown = shown.public_key();
        if self.trusted.iter().any(|k| k.key_data() == shown.key_data()) {
            return Ok(true);
        }
        let (host, port, fp) = (self.host.clone(), self.port, fingerprint(&shown));
        let key = shown
            .to_openssh()
            .map_err(|e| Error::Trust(std::io::Error::other(e)))?;
        let problem = if self.trusted.is_empty() {
            Error::HostKeyUnknown {
                host,
                port,
                key,
                fingerprint: fp,
            }
        } else {
            let trusted = self.trusted.iter().map(fingerprint).collect();
            Error::HostKeyChanged {
                host,
                port,
                key,
                fingerprint: fp,
                trusted,
            }
        };
        *self.verdict.lock().unwrap() = Some(problem);
        Ok(false)
    }
}

async fn sign_in(
    stream: BoxTransport,
    server: &Endpoint,
    trust: &Arc<TrustStore>,
    remote: Remote,
) -> Result<Handle<Guard>, Error> {
    let trusted = trust.keys(&server.host, server.port)?;
    let mut config = client::Config {
        keepalive_interval: Some(Duration::from_secs(25)),
        keepalive_max: 3,
        nodelay: true,
        ..Default::default()
    };
    // Ask for the kind of key we already know. Otherwise a server with several host
    // keys could offer a different one and look like an impostor.
    if !trusted.is_empty() {
        let known = |a: &Algorithm| trusted.iter().any(|k| same_kind(&k.algorithm(), a));
        let mut order = config.preferred.key.to_vec();
        order.sort_by_key(|a| !known(a));
        config.preferred.key = order.into();
    }

    let verdict = Arc::new(Mutex::new(None));
    let guard = Guard {
        host: server.host.clone(),
        port: server.port,
        trusted,
        verdict: verdict.clone(),
        remote,
    };
    let connected = client::connect_stream(Arc::new(config), stream, guard).await;
    if let Some(problem) = verdict.lock().unwrap().take() {
        return Err(problem);
    }
    let mut handle = connected?;
    authenticate(&mut handle, server).await?;
    Ok(handle)
}

fn same_kind(a: &Algorithm, b: &Algorithm) -> bool {
    a == b || matches!((a, b), (Algorithm::Rsa { .. }, Algorithm::Rsa { .. }))
}

async fn authenticate(handle: &mut Handle<Guard>, server: &Endpoint) -> Result<(), Error> {
    let accepted = match &server.auth {
        Auth::Password(None) => {
            return Err(Error::NeedsPassword {
                name: server.name.clone(),
            });
        }
        Auth::Password(Some(password)) => with_password(handle, &server.user, password).await?,
        Auth::Key { path, passphrase } => {
            let key = read_key(path, passphrase.as_ref(), &server.name)?;
            with_key(handle, &server.user, key).await?
        }
        Auth::Automatic => with_agent(handle, &server.user).await || with_usual_keys(handle, server).await?,
    };
    if accepted {
        return Ok(());
    }
    Err(Error::SignInRefused {
        name: server.name.clone(),
        user: server.user.clone(),
    })
}

fn read_key(path: &Path, passphrase: Option<&Secret>, name: &str) -> Result<PrivateKey, Error> {
    let shown = path.display().to_string();
    load_secret_key(path, passphrase.map(Secret::expose)).map_err(|e| match (&e, passphrase) {
        (russh::keys::Error::KeyIsEncrypted, _) => Error::NeedsPassphrase {
            name: name.into(),
            path: shown,
        },
        (russh::keys::Error::IO(_), _) | (_, None) => Error::Key {
            path: shown,
            reason: e.to_string(),
        },
        (_, Some(_)) => Error::NeedsPassphrase {
            name: name.into(),
            path: shown,
        },
    })
}

async fn with_key(handle: &mut Handle<Guard>, user: &str, key: PrivateKey) -> Result<bool, Error> {
    let hash = handle.best_supported_rsa_hash().await?.flatten();
    let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
    Ok(handle.authenticate_publickey(user, key).await?.success())
}

async fn with_usual_keys(handle: &mut Handle<Guard>, server: &Endpoint) -> Result<bool, Error> {
    let Some(home) = std::env::home_dir() else {
        return Ok(false);
    };
    let mut locked = None;
    for file in ["id_ed25519", "id_ecdsa", "id_rsa"] {
        let path: PathBuf = home.join(".ssh").join(file);
        if !path.exists() {
            continue;
        }
        match read_key(&path, None, &server.name) {
            Ok(key) => {
                if with_key(handle, &server.user, key).await? {
                    return Ok(true);
                }
            }
            Err(e @ Error::NeedsPassphrase { .. }) => locked = locked.or(Some(e)),
            Err(_) => {}
        }
    }
    locked.map_or(Ok(false), Err)
}

async fn with_agent(handle: &mut Handle<Guard>, user: &str) -> bool {
    #[cfg(unix)]
    let agent = AgentClient::connect_env().await.map(|a| a.dynamic());
    #[cfg(windows)]
    let agent = AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent")
        .await
        .map(|a| a.dynamic());
    let Ok(mut agent) = agent else { return false };
    let Ok(identities) = agent.request_identities().await else {
        return false;
    };
    let hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
    for identity in identities {
        let key = identity.public_key().into_owned();
        let hash = matches!(key.algorithm(), Algorithm::Rsa { .. })
            .then_some(hash)
            .flatten();
        match handle
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
        {
            Ok(result) if result.success() => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

async fn with_password(handle: &mut Handle<Guard>, user: &str, password: &Secret) -> Result<bool, Error> {
    let AuthResult::Failure {
        remaining_methods, ..
    } = handle.authenticate_password(user, password.expose()).await?
    else {
        return Ok(true);
    };
    if !remaining_methods.contains(&MethodKind::KeyboardInteractive) {
        return Ok(false);
    }
    // Some servers only ask through prompts. Answer hidden ones with the password,
    // and give up on anything else rather than guess.
    let mut answer = handle.authenticate_keyboard_interactive_start(user, None).await?;
    for _ in 0..4 {
        match answer {
            KeyboardInteractiveAuthResponse::Success => return Ok(true),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                if prompts.iter().any(|p| p.echo) {
                    return Ok(false);
                }
                let replies = prompts.iter().map(|_| password.expose().to_string()).collect();
                answer = handle.authenticate_keyboard_interactive_respond(replies).await?;
            }
        }
    }
    Ok(false)
}
