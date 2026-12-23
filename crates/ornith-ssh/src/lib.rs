//! SSH sessions over any route.

mod connect;
mod error;
mod files;
mod forward;
mod shell;
mod trust;

pub use connect::{Connection, Progress, connect, test_stops};
pub use error::Error;
pub use files::{Entry, EntryKind, Files, join, open_files};
pub use forward::{Forward, Kind as ForwardKind, forward};
pub use ornith_route::{RouteError, ServiceToken};
pub use shell::{Output, ShellReader, ShellWriter, open_shell};
pub use trust::TrustStore;

use std::fmt;
use std::path::PathBuf;

/// A password or passphrase that never shows up in logs.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Clone, Debug)]
pub enum Auth {
    /// The system SSH agent, then the usual key files.
    Automatic,
    Key {
        path: PathBuf,
        passphrase: Option<Secret>,
    },
    Password(Option<Secret>),
}

/// A server to sign in to.
#[derive(Clone, Debug)]
pub struct Endpoint {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: Auth,
}

/// Something between this device and the server.
#[derive(Clone, Debug)]
pub enum Stop {
    Jump(Endpoint),
    Socks5 {
        host: String,
        port: u16,
    },
    HttpProxy {
        host: String,
        port: u16,
    },
    Cloudflare {
        hostname: String,
        token: Option<ServiceToken>,
    },
    /// A stand-in for Cloudflare on this machine, for tests.
    #[doc(hidden)]
    LocalTunnel {
        port: u16,
        token: Option<ServiceToken>,
    },
}

#[derive(Clone, Debug)]
pub struct Route {
    pub stops: Vec<Stop>,
    pub target: Endpoint,
}
