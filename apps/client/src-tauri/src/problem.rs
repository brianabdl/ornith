use crate::plan::{Plan, passphrase_key, password_key};
use ornith_ssh::{Error, RouteError};
use serde::Serialize;

/// Why something did not work, in a form the interface can act on.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub title: String,
    pub help: String,
    /// Which stop failed. The server itself is the last one.
    pub stop: Option<usize>,
    pub needs: Option<Box<Needs>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Needs {
    Secret {
        key: String,
        label: String,
    },
    Trust {
        host: String,
        port: u16,
        key: String,
        fingerprint: String,
        trusted: Vec<String>,
    },
}

impl Problem {
    pub fn new(title: impl Into<String>, help: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            help: help.into(),
            stop: None,
            needs: None,
        }
    }

    pub fn needs_secret(key: String, label: String) -> Self {
        let needs = Some(Box::new(Needs::Secret {
            key,
            label: label.clone(),
        }));
        Self {
            needs,
            ..Self::new(label, "Ornith keeps it in memory until you quit.")
        }
    }

    pub fn at(plan: &Plan, stop: usize, error: Error) -> Self {
        let name = &plan.names[stop];
        let problem = match error {
            Error::NeedsPassword { .. } => {
                let id = plan.hosts[stop].as_deref().unwrap_or_default();
                Self::needs_secret(password_key(id), format!("Password for {name}"))
            }
            Error::NeedsPassphrase { path, .. } => {
                Self::needs_secret(passphrase_key(&path), format!("Passphrase for {path}"))
            }
            Error::HostKeyUnknown {
                host,
                port,
                key,
                fingerprint,
            } => Self {
                needs: Some(Box::new(Needs::Trust {
                    host,
                    port,
                    key,
                    fingerprint,
                    trusted: vec![],
                })),
                ..Self::new(
                    format!("{name} is new"),
                    "Check its fingerprint before you connect.",
                )
            },
            Error::HostKeyChanged {
                host,
                port,
                key,
                fingerprint,
                trusted,
            } => Self {
                needs: Some(Box::new(Needs::Trust {
                    host,
                    port,
                    key,
                    fingerprint,
                    trusted,
                })),
                ..Self::new(
                    format!("This may not be {name}"),
                    "Its host key is different from last time.",
                )
            },
            Error::SignInRefused { user, .. } => Self::new(
                format!("{name} did not accept the sign-in"),
                format!(
                    "Check that {user} is the right user, and that the server allows this key or password."
                ),
            ),
            Error::Key { path, reason } => Self::new(format!("Could not use the key {path}"), reason),
            Error::Timeout(_) => Self::new(
                format!("{name} did not answer"),
                "Check that it is running and that a firewall is not blocking the connection.",
            ),
            Error::Trust(e) => Self::new("Could not check the trusted keys", e.to_string()),
            Error::Ssh(e) => Self::new(format!("The connection to {name} failed"), e.to_string()),
            Error::Route(e) => Self::from_route(name, e),
            Error::ForwardRefused(place) => Self::new(
                format!("Could not listen on {place}"),
                "Another program may be using that port. Pick another one.",
            ),
            Error::Forward(e) => Self::new("A forwarded connection failed", e.to_string()),
            Error::Files(e) => Self::new("A file transfer failed", e),
        };
        Self {
            stop: Some(stop),
            ..problem
        }
    }

    fn from_route(name: &str, error: RouteError) -> Self {
        let did_not_answer = format!("{name} did not answer");
        match error {
            RouteError::UnknownHost(host) => Self::new(
                format!("Could not find {host}"),
                "Check the address, and that you are online.",
            ),
            RouteError::Refused(at) => Self::new(
                did_not_answer,
                format!("Nothing is listening on {at}. Check that SSH is running there."),
            ),
            RouteError::Unreachable(at) => Self::new(
                did_not_answer,
                format!(
                    "No answer from {at}. Check that SSH is running there and that a firewall allows it."
                ),
            ),
            RouteError::Proxy(reason) => Self::new(format!("The proxy could not reach {name}"), reason),
            RouteError::CloudflareLogin(host) => Self::new(
                "Cloudflare wants a sign-in",
                format!("{host} is protected by Cloudflare Access. Add a service token to this stop."),
            ),
            RouteError::CloudflareDenied(host) => Self::new(
                "Cloudflare did not accept the service token",
                format!("Check the token, and that the Access policy for {host} allows it."),
            ),
            RouteError::CloudflareNoTunnel(host) => Self::new(
                "This hostname is not an SSH tunnel",
                format!("Check that a Cloudflare Tunnel sends {host} to an ssh:// service and is running."),
            ),
            RouteError::Tls(host, reason) => {
                Self::new(format!("Could not open a secure connection to {host}"), reason)
            }
            RouteError::Io(e) => Self::new(format!("The connection to {name} was cut"), e.to_string()),
        }
    }
}
