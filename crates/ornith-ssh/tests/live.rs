//! Runs every kind of route against a real OpenSSH server on this machine.

use ornith_ssh::*;
use std::fs;
use std::net::TcpListener as StdListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};

struct Server {
    process: Child,
    port: u16,
    dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn free_port() -> u16 {
    StdListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn keygen(path: PathBuf, passphrase: &str) -> PathBuf {
    let _ = fs::remove_file(&path);
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", passphrase, "-f"])
        .arg(&path)
        .status();
    assert!(made.expect("ssh-keygen is needed for these tests").success());
    path
}

impl Server {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let host_key = keygen(dir.path().join("host"), "");
        let plain = keygen(dir.path().join("plain"), "");
        let locked = keygen(dir.path().join("locked"), "open sesame");
        let allowed = [plain, locked].map(|k| fs::read_to_string(k.with_extension("pub")).unwrap());
        fs::write(dir.path().join("allowed"), allowed.concat()).unwrap();
        let port = free_port();
        let config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\nStrictModes no\n\
             PidFile none\nUsePAM no\nPermitRootLogin yes\nSubsystem sftp internal-sftp\n",
            host_key.display(),
            dir.path().join("allowed").display()
        );
        fs::write(dir.path().join("config"), config).unwrap();
        #[allow(clippy::zombie_processes, reason = "Drop waits for it")]
        let process = Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(dir.path().join("config"))
            .stderr(Stdio::null())
            .spawn()
            .expect("an OpenSSH server is needed for these tests");
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return Self { process, port, dir };
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        panic!("sshd did not start");
    }

    fn endpoint(&self) -> Endpoint {
        Endpoint {
            name: "test".into(),
            host: "127.0.0.1".into(),
            port: self.port,
            user: String::from_utf8(Command::new("whoami").output().unwrap().stdout)
                .unwrap()
                .trim()
                .into(),
            auth: Auth::Key {
                path: self.dir.path().join("plain"),
                passphrase: None,
            },
        }
    }

    fn empty_trust(&self) -> Arc<TrustStore> {
        Arc::new(TrustStore::new(self.dir.path().join("trusted"), None))
    }

    fn trust(&self) -> Arc<TrustStore> {
        let trust = self.empty_trust();
        let key = fs::read_to_string(self.dir.path().join("host.pub")).unwrap();
        trust.trust("127.0.0.1", self.port, &key).unwrap();
        trust
    }

    fn route(&self, stops: Vec<Stop>) -> Route {
        Route {
            stops,
            target: self.endpoint(),
        }
    }
}

/// Runs `command` in a shell and returns everything it printed.
async fn run(connection: &Connection, command: &str) -> String {
    let (mut reader, _writer) = open_shell(connection, 100, 30, &format!("{command}; exit 7"))
        .await
        .unwrap();
    let mut seen = vec![];
    loop {
        match reader.next().await {
            Output::Data(data) => seen.extend(data),
            Output::Ended(code) => {
                assert_eq!(code, Some(7));
                return String::from_utf8_lossy(&seen).into_owned();
            }
        }
    }
}

async fn works(server: &Server, stops: Vec<Stop>) {
    let route = server.route(stops);
    let mut seen = vec![];
    let connection = connect(&route, &server.trust(), |p| seen.push(p.stop))
        .await
        .unwrap();
    assert_eq!(seen, (0..=route.stops.len()).collect::<Vec<_>>());
    assert!(run(&connection, "echo $((6*7))fish").await.contains("42fish"));
    connection.close().await;
}

/// Accepts connections forever, handing each to `serve`.
async fn listen<F, Fut>(serve: F) -> u16
where
    F: Fn(TcpStream) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(serve(stream));
        }
    });
    port
}

async fn socks_proxy() -> u16 {
    listen(|mut s| async move {
        let mut b = [0; 262];
        s.read_exact(&mut b[..2]).await.unwrap();
        let methods = b[1] as usize;
        s.read_exact(&mut b[..methods]).await.unwrap();
        s.write_all(&[5, 0]).await.unwrap();
        s.read_exact(&mut b[..4]).await.unwrap();
        let host = match b[3] {
            1 => {
                s.read_exact(&mut b[..4]).await.unwrap();
                std::net::Ipv4Addr::new(b[0], b[1], b[2], b[3]).to_string()
            }
            3 => {
                let n = s.read_u8().await.unwrap() as usize;
                s.read_exact(&mut b[..n]).await.unwrap();
                String::from_utf8(b[..n].to_vec()).unwrap()
            }
            other => panic!("address type {other}"),
        };
        let port = s.read_u16().await.unwrap();
        let mut out = TcpStream::connect((host, port)).await.unwrap();
        s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
        let _ = copy_bidirectional(&mut s, &mut out).await;
    })
    .await
}

async fn http_proxy() -> u16 {
    listen(|mut s| async move {
        let mut head = vec![];
        while !head.ends_with(b"\r\n\r\n") {
            head.push(s.read_u8().await.unwrap());
        }
        let head = String::from_utf8(head).unwrap();
        let target = head.split(' ').nth(1).unwrap().to_string();
        let mut out = TcpStream::connect(target).await.unwrap();
        s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .await
            .unwrap();
        let _ = copy_bidirectional(&mut s, &mut out).await;
    })
    .await
}

/// Behaves like a tunnel hostname: WebSocket in, SSH out, with an optional sign-in.
async fn tunnel(ssh: u16, needs_token: bool) -> u16 {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
    listen(move |s| async move {
        #[allow(clippy::result_large_err)]
        let check = |request: &Request, response: Response| {
            let sent = |n: &str| {
                request
                    .headers()
                    .get(n)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
            };
            let good = sent("cf-access-client-id") == "id" && sent("cf-access-client-secret") == "hush";
            if !needs_token || good {
                return Ok(response);
            }
            let mut login = ErrorResponse::new(None);
            *login.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::FOUND;
            let to = "https://team.example.com/cdn-cgi/access/login/ssh.example.com";
            login.headers_mut().insert("location", to.parse().unwrap());
            Err(login)
        };
        let Ok(socket) = tokio_tungstenite::accept_hdr_async(s, check).await else {
            return;
        };
        let (mut to_user, mut from_user) = socket.split();
        let (mut read, mut write) = TcpStream::connect(("127.0.0.1", ssh)).await.unwrap().into_split();
        tokio::spawn(async move {
            while let Some(Ok(Message::Binary(data))) = from_user.next().await {
                if write.write_all(&data).await.is_err() {
                    break;
                }
            }
        });
        let mut buf = vec![0; 16 * 1024];
        while let Ok(n @ 1..) = read.read(&mut buf).await {
            if to_user
                .send(Message::Binary(buf[..n].to_vec().into()))
                .await
                .is_err()
            {
                break;
            }
        }
    })
    .await
}

fn token(secret: &str) -> Option<ServiceToken> {
    Some(ServiceToken {
        id: "id".into(),
        secret: secret.into(),
    })
}

#[tokio::test]
async fn direct() {
    works(&Server::start(), vec![]).await;
}

#[tokio::test]
async fn through_a_jump_host() {
    let server = Server::start();
    works(&server, vec![Stop::Jump(server.endpoint())]).await;
}

#[tokio::test]
async fn through_a_socks5_proxy() {
    let port = socks_proxy().await;
    works(
        &Server::start(),
        vec![Stop::Socks5 {
            host: "127.0.0.1".into(),
            port,
        }],
    )
    .await;
}

#[tokio::test]
async fn through_an_http_proxy() {
    let port = http_proxy().await;
    works(
        &Server::start(),
        vec![Stop::HttpProxy {
            host: "127.0.0.1".into(),
            port,
        }],
    )
    .await;
}

#[tokio::test]
async fn through_a_tunnel() {
    let server = Server::start();
    let port = tunnel(server.port, true).await;
    works(
        &server,
        vec![Stop::LocalTunnel {
            port,
            token: token("hush"),
        }],
    )
    .await;
}

#[tokio::test]
async fn through_a_proxy_then_a_tunnel_then_a_jump_host() {
    let server = Server::start();
    let tunnel = tunnel(server.port, false).await;
    let stops = vec![
        Stop::Socks5 {
            host: "127.0.0.1".into(),
            port: socks_proxy().await,
        },
        Stop::LocalTunnel {
            port: tunnel,
            token: None,
        },
        Stop::Jump(server.endpoint()),
    ];
    works(&server, stops).await;
}

async fn fails(server: &Server, stops: Vec<Stop>) -> (usize, Error) {
    connect(&server.route(stops), &server.trust(), |_| {})
        .await
        .err()
        .expect("should fail")
}

#[tokio::test]
async fn says_when_the_tunnel_wants_a_sign_in() {
    let server = Server::start();
    let port = tunnel(server.port, true).await;
    let (stop, e) = fails(&server, vec![Stop::LocalTunnel { port, token: None }]).await;
    assert_eq!(
        (stop, e.to_string().as_str()),
        (0, "localhost needs a Cloudflare sign-in")
    );
    let (_, e) = fails(
        &server,
        vec![Stop::LocalTunnel {
            port,
            token: token("wrong"),
        }],
    )
    .await;
    assert!(e.to_string().contains("did not accept the service token"));
}

#[tokio::test]
async fn names_the_stop_that_failed() {
    let server = Server::start();
    let mut route = server.route(vec![Stop::Jump(server.endpoint())]);
    route.target.port = free_port();
    let (stop, e) = connect(&route, &server.trust(), |_| {}).await.err().unwrap();
    assert_eq!(stop, 1);
    assert!(
        e.to_string().starts_with("no answer from 127.0.0.1 on port"),
        "{e}"
    );
}

#[tokio::test]
async fn asks_about_a_new_server_and_remembers_the_answer() {
    let server = Server::start();
    let trust = server.empty_trust();
    let (_, e) = connect(&server.route(vec![]), &trust, |_| {})
        .await
        .err()
        .unwrap();
    let Error::HostKeyUnknown {
        host,
        port,
        key,
        fingerprint,
    } = e
    else {
        panic!("{e}")
    };
    assert!(fingerprint.starts_with("SHA256:"));
    trust.trust(&host, port, &key).unwrap();
    connect(&server.route(vec![]), &trust, |_| {})
        .await
        .map_err(|e| e.1)
        .unwrap();
}

#[tokio::test]
async fn blocks_a_changed_host_key_until_it_is_replaced() {
    let server = Server::start();
    let trust = server.trust();
    let other = keygen(server.dir.path().join("other"), "");
    let other = fs::read_to_string(other.with_extension("pub")).unwrap();
    trust.trust("127.0.0.1", server.port, &other).unwrap();
    let (_, e) = connect(&server.route(vec![]), &trust, |_| {})
        .await
        .err()
        .unwrap();
    let Error::HostKeyChanged {
        host,
        port,
        key,
        fingerprint,
        trusted,
    } = e
    else {
        panic!("{e}")
    };
    assert_eq!(trusted.len(), 1);
    assert_ne!(trusted[0], fingerprint);
    trust.trust(&host, port, &key).unwrap();
    connect(&server.route(vec![]), &trust, |_| {})
        .await
        .map_err(|e| e.1)
        .unwrap();
}

#[tokio::test]
async fn opens_a_locked_key_only_with_its_passphrase() {
    let server = Server::start();
    let mut route = server.route(vec![]);
    for (given, works) in [(None, false), (Some("wrong"), false), (Some("open sesame"), true)] {
        let passphrase = given.map(Secret::new);
        route.target.auth = Auth::Key {
            path: server.dir.path().join("locked"),
            passphrase,
        };
        match connect(&route, &server.trust(), |_| {}).await {
            Ok(_) => assert!(works, "{given:?}"),
            Err((_, e)) => assert!(
                !works && matches!(e, Error::NeedsPassphrase { .. }),
                "{given:?} {e}"
            ),
        }
    }
}

#[tokio::test]
async fn reports_a_refused_sign_in() {
    let server = Server::start();
    let mut route = server.route(vec![]);
    route.target.auth = Auth::Key {
        path: server.dir.path().join("host"),
        passphrase: None,
    };
    let (_, e) = connect(&route, &server.trust(), |_| {}).await.err().unwrap();
    assert!(matches!(e, Error::SignInRefused { .. }), "{e}");
}

#[tokio::test]
async fn carries_a_lot_of_output_intact() {
    let server = Server::start();
    let port = tunnel(server.port, false).await;
    let route = server.route(vec![Stop::LocalTunnel { port, token: None }]);
    let connection = connect(&route, &server.trust(), |_| {})
        .await
        .map_err(|e| e.1)
        .unwrap();
    let started = Instant::now();
    let text = run(&connection, "seq 1 1000000").await;
    assert!(text.contains("\r\n999999\r\n1000000\r\n"));
    eprintln!("{:.1} MB in {:?}", text.len() as f64 / 1e6, started.elapsed());
}

#[tokio::test]
async fn echoes_typing_without_delay() {
    let server = Server::start();
    let route = server.route(vec![Stop::Jump(server.endpoint())]);
    let connection = connect(&route, &server.trust(), |_| {})
        .await
        .map_err(|e| e.1)
        .unwrap();
    let (mut reader, writer) = open_shell(&connection, 80, 24, "stty raw -echo; echo rea''dy; cat")
        .await
        .unwrap();
    let mut seen = vec![];
    while !String::from_utf8_lossy(&seen).contains("ready") {
        let Output::Data(data) = reader.next().await else {
            panic!("the shell ended")
        };
        seen.extend(data);
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut slowest = Duration::ZERO;
    for _ in 0..50 {
        let started = Instant::now();
        writer.write(b"x".to_vec()).await.unwrap();
        let Output::Data(data) = reader.next().await else {
            panic!("the shell ended")
        };
        assert!(data.contains(&b'x'));
        slowest = slowest.max(started.elapsed());
    }
    eprintln!("slowest echo {slowest:?}");
    assert!(slowest < Duration::from_millis(100), "{slowest:?}");
}

/// A server that answers every line with the same line in capitals.
async fn shouting() -> u16 {
    listen(|mut stream| async move {
        let mut buffer = [0; 1024];
        while let Ok(n @ 1..) = stream.read(&mut buffer).await {
            let loud = buffer[..n].to_ascii_uppercase();
            if stream.write_all(&loud).await.is_err() {
                break;
            }
        }
    })
    .await
}

/// Sends `said` and reads an answer as long as it.
async fn ask(stream: &mut TcpStream, said: &[u8]) -> Vec<u8> {
    hear(stream, said, said.len()).await
}

async fn hear(stream: &mut TcpStream, said: &[u8], length: usize) -> Vec<u8> {
    stream.write_all(said).await.unwrap();
    let mut heard = vec![0; length];
    stream.read_exact(&mut heard).await.unwrap();
    heard
}

const HERE: &str = "127.0.0.1:0";

#[tokio::test]
async fn forwards_a_local_port() {
    let server = Server::start();
    let connection = connect(&server.route(vec![]), &server.trust(), |_| ())
        .await
        .unwrap();
    let kind = ForwardKind::Local {
        host: "127.0.0.1".into(),
        port: shouting().await,
    };
    let forward = forward(&connection, kind, HERE.parse().unwrap()).await.unwrap();
    assert!(forward.listening.ip().is_loopback());
    // Two connections at once, to check they do not share a channel.
    let mut one = TcpStream::connect(forward.listening).await.unwrap();
    let mut two = TcpStream::connect(forward.listening).await.unwrap();
    assert_eq!(ask(&mut one, b"hello").await, b"HELLO");
    assert_eq!(ask(&mut two, b"there").await, b"THERE");
    // A large exchange arrives whole.
    let big = vec![b'a'; 4 << 20];
    let (mut read, mut write) = one.into_split();
    let sent = tokio::spawn(async move { write.write_all(&big).await.unwrap() });
    let mut back = vec![0; 4 << 20];
    read.read_exact(&mut back).await.unwrap();
    sent.await.unwrap();
    assert!(back.iter().all(|&b| b == b'A'));

    forward.stop().await;
    connection.close().await;
}

#[tokio::test]
async fn forwards_a_remote_port() {
    let server = Server::start();
    let connection = connect(&server.route(vec![]), &server.trust(), |_| ())
        .await
        .unwrap();
    let kind = ForwardKind::Remote {
        host: "127.0.0.1".into(),
        port: shouting().await,
    };
    let forward = forward(&connection, kind, HERE.parse().unwrap()).await.unwrap();
    assert_ne!(forward.listening.port(), 0);
    // The server listens; connecting to it there reaches the shouting server here.
    let mut there = TcpStream::connect(forward.listening).await.unwrap();
    assert_eq!(ask(&mut there, b"far away").await, b"FAR AWAY");
    drop(there);

    let port = forward.listening;
    forward.stop().await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        TcpStream::connect(port).await.is_err(),
        "the server still listens after stop"
    );
    connection.close().await;
}

#[tokio::test]
async fn forwards_through_socks() {
    let server = Server::start();
    let connection = connect(&server.route(vec![]), &server.trust(), |_| ())
        .await
        .unwrap();
    let forward = forward(&connection, ForwardKind::Socks, HERE.parse().unwrap())
        .await
        .unwrap();
    let target = shouting().await;

    // By name, as browsers usually ask.
    let mut proxy = TcpStream::connect(forward.listening).await.unwrap();
    assert_eq!(hear(&mut proxy, &[5, 1, 0], 2).await, [5, 0]);
    let mut request = vec![5, 1, 0, 3, 9];
    request.extend(b"localhost");
    request.extend(target.to_be_bytes());
    assert_eq!(hear(&mut proxy, &request, 10).await[..2], [5, 0]);
    assert_eq!(ask(&mut proxy, b"socks").await, b"SOCKS");

    // A port with nothing behind it is refused, not left hanging.
    let mut proxy = TcpStream::connect(forward.listening).await.unwrap();
    assert_eq!(hear(&mut proxy, &[5, 1, 0], 2).await, [5, 0]);
    let mut request = vec![5, 1, 0, 1, 127, 0, 0, 1];
    request.extend(free_port().to_be_bytes());
    assert_eq!(hear(&mut proxy, &request, 10).await[..2], [5, 4]);

    forward.stop().await;
    connection.close().await;
}

#[tokio::test]
async fn says_when_a_port_is_taken() {
    let server = Server::start();
    let connection = connect(&server.route(vec![]), &server.trust(), |_| ())
        .await
        .unwrap();
    let taken = TcpListener::bind(HERE).await.unwrap();
    let at = taken.local_addr().unwrap();
    let failed = forward(&connection, ForwardKind::Socks, at).await.err().unwrap();
    assert!(matches!(failed, Error::ForwardRefused(_)), "{failed:?}");
    connection.close().await;
}

async fn works_with_files(server: &Server, stops: Vec<Stop>) {
    let connection = connect(&server.route(stops), &server.trust(), |_| ())
        .await
        .unwrap();
    let files = open_files(&connection).await.unwrap();
    let here = tempfile::tempdir().unwrap();
    let there = files.resolve(&here.path().display().to_string()).await.unwrap();

    // Upload, list, download: the bytes come back unchanged.
    let original: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let local = here.path().join("original");
    fs::write(&local, &original).unwrap();
    let folder = join(&there, "inbox");
    files.make_folder(&folder).await.unwrap();
    let mut last = (0, 0);
    files
        .upload(&local, &join(&folder, "data.bin"), |done, total| {
            last = (done, total)
        })
        .await
        .unwrap();
    assert_eq!(last, (3_000_000, 3_000_000));
    let listed = files.list(&there).await.unwrap();
    assert_eq!(listed[0].name, "inbox");
    assert_eq!(listed[0].kind, EntryKind::Folder);
    let inside = files.list(&folder).await.unwrap();
    assert_eq!((inside[0].name.as_str(), inside[0].size), ("data.bin", 3_000_000));
    let back = here.path().join("back");
    files
        .download(&join(&folder, "data.bin"), &back, |_, _| ())
        .await
        .unwrap();
    assert_eq!(fs::read(&back).unwrap(), original);
    assert!(!here.path().join("back.ornith-part").exists());

    // Rename refuses to replace, then works; delete removes a whole folder.
    files
        .upload(&local, &join(&folder, "other.bin"), |_, _| ())
        .await
        .unwrap();
    let taken = files
        .rename(&join(&folder, "data.bin"), &join(&folder, "other.bin"))
        .await;
    assert!(matches!(taken, Err(Error::Files(_))), "{taken:?}");
    files
        .rename(&join(&folder, "data.bin"), &join(&folder, "renamed.bin"))
        .await
        .unwrap();
    assert!(files.exists(&join(&folder, "renamed.bin")).await.unwrap());
    files.make_folder(&join(&folder, "deeper")).await.unwrap();
    files.delete(&folder).await.unwrap();
    assert!(!files.exists(&folder).await.unwrap());

    let missing = files.list(&join(&there, "nowhere")).await.err().unwrap();
    assert_eq!(missing.to_string(), "it does not exist");
    files.close().await;
    connection.close().await;
}

#[tokio::test]
async fn files_directly() {
    let server = Server::start();
    works_with_files(&server, vec![]).await;
}

#[tokio::test]
async fn files_through_a_proxy_then_a_tunnel_then_a_jump_host() {
    let server = Server::start();
    let tunnel = tunnel(server.port, false).await;
    let stops = vec![
        Stop::Socks5 {
            host: "127.0.0.1".into(),
            port: socks_proxy().await,
        },
        Stop::LocalTunnel {
            port: tunnel,
            token: None,
        },
        Stop::Jump(server.endpoint()),
    ];
    works_with_files(&server, stops).await;
}

/// The 1 GB upload from the milestone. Slow, so it runs only when asked:
/// `cargo test -p ornith-ssh --test live -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn uploads_one_gigabyte() {
    let server = Server::start();
    let connection = connect(&server.route(vec![]), &server.trust(), |_| ())
        .await
        .unwrap();
    let files = open_files(&connection).await.unwrap();
    let here = tempfile::tempdir().unwrap();
    let local = here.path().join("big");
    let file = fs::File::create(&local).unwrap();
    file.set_len(1 << 30).unwrap();
    let started = Instant::now();
    let there = join(&here.path().display().to_string(), "big.copy");
    files.upload(&local, &there, |_, _| ()).await.unwrap();
    let took = started.elapsed();
    eprintln!(
        "1 GiB uploaded in {took:?}, {:.0} MB/s",
        (1u64 << 30) as f64 / 1e6 / took.as_secs_f64()
    );
    assert_eq!(fs::metadata(&there).unwrap().len(), 1 << 30);
    connection.close().await;
}

#[tokio::test]
async fn tests_part_of_a_route() {
    let server = Server::start();
    let tunnel = tunnel(server.port, false).await;
    let route = server.route(vec![
        Stop::Socks5 {
            host: "127.0.0.1".into(),
            port: socks_proxy().await,
        },
        Stop::LocalTunnel {
            port: tunnel,
            token: None,
        },
        Stop::Jump(server.endpoint()),
    ]);
    // Up to the tunnel: two stops reached, nothing signed in.
    let mut reached = vec![];
    test_stops(&route, 2, &server.trust(), |p| reached.push(p.stop))
        .await
        .unwrap();
    assert_eq!(reached, [0, 1]);
    // Up to the jump host, which signs in.
    let mut reached = vec![];
    test_stops(&route, 3, &server.trust(), |p| reached.push(p.stop))
        .await
        .unwrap();
    assert_eq!(reached, [0, 1, 2]);

    // A dead proxy is named as the first stop, whatever comes after.
    let mut broken = route.clone();
    broken.stops[0] = Stop::Socks5 {
        host: "127.0.0.1".into(),
        port: free_port(),
    };
    let (stop, _) = test_stops(&broken, 1, &server.trust(), |_| ()).await.unwrap_err();
    assert_eq!(stop, 0);
}
