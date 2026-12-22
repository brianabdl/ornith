//! Turns a saved host into a route the SSH core can follow.

use crate::model::{Host, HostStop, SignIn};
use ornith_ssh::{Auth, Endpoint, Route, Secret, ServiceToken, Stop};
use std::collections::HashMap;

/// Passwords, passphrases and tokens for this run of the app. Never written anywhere.
pub type Secrets = HashMap<String, String>;

pub struct Plan {
    pub route: Route,
    /// The host behind each stop, when it is one the user saved. The server is last.
    pub hosts: Vec<Option<String>>,
    pub names: Vec<String>,
}

pub enum Missing {
    Host,
    Token { key: String, hostname: String },
}

pub fn password_key(host_id: &str) -> String {
    format!("password:{host_id}")
}
pub fn passphrase_key(path: &str) -> String {
    format!("passphrase:{path}")
}
pub fn token_key(id: &str) -> String {
    format!("token:{id}")
}

pub fn plan(host: &Host, find: impl Fn(&str) -> Option<Host>, secrets: &Secrets) -> Result<Plan, Missing> {
    let mut plan = Plan {
        route: Route {
            stops: vec![],
            target: endpoint(host, secrets),
        },
        hosts: vec![],
        names: vec![],
    };
    for stop in &host.route {
        let (stop, id, name) = match stop {
            HostStop::Jump { host_id } => {
                let jump = find(host_id).ok_or(Missing::Host)?;
                (Stop::Jump(endpoint(&jump, secrets)), Some(jump.id), jump.name)
            }
            HostStop::Socks5 { host, port } => (
                Stop::Socks5 {
                    host: host.clone(),
                    port: *port,
                },
                None,
                "SOCKS5 proxy".into(),
            ),
            HostStop::HttpProxy { host, port } => (
                Stop::HttpProxy {
                    host: host.clone(),
                    port: *port,
                },
                None,
                "HTTP proxy".into(),
            ),
            HostStop::Cloudflare { hostname, token_id } => {
                let token = match token_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
                    None => None,
                    Some(id) => {
                        let key = token_key(id);
                        let Some(secret) = secrets.get(&key) else {
                            return Err(Missing::Token {
                                key,
                                hostname: hostname.clone(),
                            });
                        };
                        Some(ServiceToken {
                            id: id.into(),
                            secret: secret.clone(),
                        })
                    }
                };
                (
                    Stop::Cloudflare {
                        hostname: hostname.clone(),
                        token,
                    },
                    None,
                    "Cloudflare".into(),
                )
            }
        };
        plan.route.stops.push(stop);
        plan.hosts.push(id);
        plan.names.push(name);
    }
    plan.hosts.push(Some(host.id.clone()));
    plan.names.push(host.name.clone());
    Ok(plan)
}

fn endpoint(host: &Host, secrets: &Secrets) -> Endpoint {
    let secret = |key: String| secrets.get(&key).map(Secret::new);
    let auth = match &host.sign_in {
        SignIn::Automatic => Auth::Automatic,
        SignIn::Password => Auth::Password(secret(password_key(&host.id))),
        SignIn::Key { path } => {
            let full = match (path.strip_prefix("~/"), std::env::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => path.into(),
            };
            let passphrase = secret(passphrase_key(&full.display().to_string()));
            Auth::Key {
                path: full,
                passphrase,
            }
        }
    };
    let user = match host.user.trim() {
        "" => std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_default(),
        user => user.into(),
    };
    Endpoint {
        name: host.name.clone(),
        host: host.address.clone(),
        port: host.port,
        user,
        auth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::host;

    #[test]
    fn keeps_the_order_and_names_of_stops() {
        let jump = host("bastion", vec![]);
        let route = vec![
            HostStop::Cloudflare {
                hostname: "ssh.example.com".into(),
                token_id: None,
            },
            HostStop::Jump {
                host_id: "bastion".into(),
            },
        ];
        let p = plan(&host("db", route), |_| Some(jump.clone()), &Secrets::new())
            .ok()
            .unwrap();
        assert_eq!(p.names, ["Cloudflare", "bastion", "db"]);
        assert_eq!(p.hosts, [None, Some("bastion".into()), Some("db".into())]);
        assert!(matches!(
            p.route.stops[..],
            [Stop::Cloudflare { .. }, Stop::Jump(_)]
        ));
    }

    #[test]
    fn asks_for_a_token_secret_before_connecting() {
        let stop = HostStop::Cloudflare {
            hostname: "ssh.example.com".into(),
            token_id: Some("abc".into()),
        };
        let db = host("db", vec![stop]);
        let missing = plan(&db, |_| None, &Secrets::new()).err();
        assert!(matches!(missing, Some(Missing::Token { key, .. }) if key == "token:abc"));
        assert!(plan(&db, |_| None, &Secrets::from([("token:abc".into(), "s".into())])).is_ok());
    }
}
