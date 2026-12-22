//! Password sign-in, against a small server that takes passwords directly or by prompt.

use ornith_ssh::*;
use russh::keys::{Algorithm, PrivateKey};
use russh::server::{self, Auth as Answer, Response};
use russh::{MethodKind, MethodSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

#[derive(Clone, Copy, PartialEq)]
enum Asks {
    Directly,
    HiddenPrompt,
    VisiblePrompt,
}

struct Server(Asks);

impl server::Handler for Server {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Answer, Self::Error> {
        let good = self.0 == Asks::Directly && user == "brian" && password == "correct";
        Ok(if good { Answer::Accept } else { Answer::reject() })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _user: &str,
        _submethods: &str,
        response: Option<Response<'a>>,
    ) -> Result<Answer, Self::Error> {
        let Some(mut replies) = response else {
            let prompts = vec![("Code: ".into(), self.0 == Asks::VisiblePrompt)].into();
            return Ok(Answer::Partial {
                name: "".into(),
                instructions: "".into(),
                prompts,
            });
        };
        let good = self.0 == Asks::HiddenPrompt && replies.next().as_deref() == Some(b"correct");
        Ok(if good { Answer::Accept } else { Answer::reject() })
    }
}

async fn sign_in(asks: Asks, password: Option<&str>) -> Result<(), Error> {
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let trusted = key.public_key().to_openssh().unwrap();
    let methods = match asks {
        Asks::Directly => vec![MethodKind::Password],
        _ => vec![MethodKind::KeyboardInteractive],
    };
    let config = Arc::new(server::Config {
        keys: vec![key],
        methods: MethodSet::from(&methods[..]),
        auth_rejection_time: Duration::from_millis(1),
        ..Default::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        if let Ok(session) = server::run_stream(config, stream, Server(asks)).await {
            let _ = session.await;
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let trust = Arc::new(TrustStore::new(dir.path().join("trusted"), None));
    trust.trust("127.0.0.1", port, &trusted).unwrap();
    let auth = Auth::Password(password.map(Secret::new));
    let target = Endpoint {
        name: "test".into(),
        host: "127.0.0.1".into(),
        port,
        user: "brian".into(),
        auth,
    };
    connect(
        &Route {
            stops: vec![],
            target,
        },
        &trust,
        |_| {},
    )
    .await
    .map(drop)
    .map_err(|e| e.1)
}

#[tokio::test]
async fn accepts_the_right_password() {
    sign_in(Asks::Directly, Some("correct")).await.unwrap();
}

#[tokio::test]
async fn answers_a_hidden_prompt() {
    sign_in(Asks::HiddenPrompt, Some("correct")).await.unwrap();
}

#[tokio::test]
async fn never_sends_the_password_to_a_visible_prompt() {
    let e = sign_in(Asks::VisiblePrompt, Some("correct")).await.unwrap_err();
    assert!(matches!(e, Error::SignInRefused { .. }), "{e}");
}

#[tokio::test]
async fn reports_a_wrong_password() {
    let e = sign_in(Asks::Directly, Some("wrong")).await.unwrap_err();
    assert!(matches!(e, Error::SignInRefused { .. }), "{e}");
}

#[tokio::test]
async fn asks_when_there_is_no_password() {
    let e = sign_in(Asks::Directly, None).await.unwrap_err();
    assert!(matches!(e, Error::NeedsPassword { .. }), "{e}");
}
