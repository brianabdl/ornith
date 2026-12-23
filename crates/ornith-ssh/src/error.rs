use ornith_route::RouteError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{host} has not been seen before")]
    HostKeyUnknown {
        host: String,
        port: u16,
        key: String,
        fingerprint: String,
    },
    #[error("{host} showed a different host key than last time")]
    HostKeyChanged {
        host: String,
        port: u16,
        key: String,
        fingerprint: String,
        trusted: Vec<String>,
    },
    #[error("{name} needs a password")]
    NeedsPassword { name: String },
    #[error("the key {path} needs its passphrase")]
    NeedsPassphrase { name: String, path: String },
    #[error("{name} did not accept the sign-in for {user}")]
    SignInRefused { name: String, user: String },
    #[error("could not read the key {path}: {reason}")]
    Key { path: String, reason: String },
    #[error("{0} took too long to answer")]
    Timeout(String),
    #[error(transparent)]
    Route(#[from] RouteError),
    /// Boxed: the SSH library's error is far larger than every other kind.
    #[error(transparent)]
    Ssh(Box<russh::Error>),
    #[error("could not update the trusted keys: {0}")]
    Trust(std::io::Error),
    #[error("could not listen on {0}")]
    ForwardRefused(String),
    #[error("{0}")]
    Files(String),
    #[error("a forwarded connection failed: {0}")]
    Forward(#[from] std::io::Error),
}

impl From<russh::Error> for Error {
    fn from(error: russh::Error) -> Self {
        Self::Ssh(Box::new(error))
    }
}
