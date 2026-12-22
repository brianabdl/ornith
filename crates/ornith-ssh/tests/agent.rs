//! Signs in with a key that only the SSH agent holds. Alone in its file because the
//! agent is found through an environment variable of the whole process.
#![cfg(unix)]

use ornith_ssh::*;
use std::fs;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

struct Kill(std::process::Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for(ready: impl Fn() -> bool) {
    for _ in 0..100 {
        if ready() {
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    panic!("a helper program did not start");
}

#[test]
fn signs_in_with_an_rsa_key_from_the_agent() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    for (name, kind) in [("host", "ed25519"), ("mine", "rsa")] {
        let key = at(name);
        let made = Command::new("ssh-keygen")
            .args(["-q", "-N", "", "-t", kind, "-f"])
            .arg(&key)
            .status();
        assert!(made.unwrap().success());
    }

    let socket = at("agent");
    let _agent = Kill(
        Command::new("ssh-agent")
            .arg("-D")
            .arg("-a")
            .arg(&socket)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for(|| socket.exists());
    let added = Command::new("ssh-add")
        .arg(at("mine"))
        .env("SSH_AUTH_SOCK", &socket)
        .stderr(Stdio::null())
        .status();
    assert!(added.unwrap().success());
    fs::remove_file(at("mine")).unwrap();

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let config = format!(
        "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\nStrictModes no\n\
         PidFile none\nUsePAM no\nPermitRootLogin yes\n",
        at("host").display(),
        at("mine.pub").display()
    );
    fs::write(at("config"), config).unwrap();
    let _server = Kill(
        Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(at("config"))
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for(|| std::net::TcpStream::connect(("127.0.0.1", port)).is_ok());

    // SAFETY: this is the only test in the process and no other thread is running yet.
    unsafe { std::env::set_var("SSH_AUTH_SOCK", &socket) };

    let user = String::from_utf8(Command::new("whoami").output().unwrap().stdout).unwrap();
    let target = Endpoint {
        name: "test".into(),
        host: "127.0.0.1".into(),
        port,
        user: user.trim().into(),
        auth: Auth::Automatic,
    };
    let trust = Arc::new(TrustStore::new(at("trusted"), None));
    trust
        .trust("127.0.0.1", port, &fs::read_to_string(at("host.pub")).unwrap())
        .unwrap();
    let route = Route {
        stops: vec![],
        target,
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime
        .block_on(connect(&route, &trust, |_| {}))
        .map_err(|e| e.1)
        .unwrap();
}
