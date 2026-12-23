//! Reads hosts from an OpenSSH client config. Never writes to it.

use crate::model::{Group, Host, HostStop, SignIn};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub hosts: Vec<Host>,
    /// What was left out, and why.
    pub notes: Vec<String>,
}

struct Block {
    patterns: Vec<String>,
    values: Vec<(String, String)>,
}

pub fn read(path: &Path, home: &Path, existing: &[Host], new_id: impl Fn() -> String) -> Imported {
    let mut blocks = vec![Block {
        patterns: vec!["*".into()],
        values: vec![],
    }];
    let mut out = Imported::default();
    parse(path, home, &mut blocks, &mut out.notes, 0);

    let mut names: Vec<&str> = vec![];
    for name in blocks.iter().flat_map(|b| &b.patterns) {
        if !name.contains(['*', '?', '!']) && !names.contains(&name.as_str()) {
            names.push(name);
        }
    }

    let mut ids: HashMap<String, String> = existing.iter().map(|h| (h.name.clone(), h.id.clone())).collect();
    let fresh: Vec<&str> = names.iter().copied().filter(|n| !ids.contains_key(*n)).collect();
    for name in &fresh {
        ids.insert(name.to_string(), new_id());
    }

    for name in fresh {
        let get = |key: &str| {
            let mut matching = blocks
                .iter()
                .filter(|b| matches(&b.patterns, name))
                .flat_map(|b| &b.values);
            matching.find(|(k, _)| k == key).map(|(_, v)| v.as_str())
        };
        let address = get("hostname").unwrap_or(name).replace("%h", name);
        let mut route = vec![];
        let jumps = get("proxyjump").filter(|j| !j.eq_ignore_ascii_case("none"));
        if let Some(jumps) = jumps {
            for jump in jumps.split(',').map(str::trim) {
                let host_id = match ids.get(jump) {
                    Some(id) => id.clone(),
                    None => {
                        let made = jump_host(jump, new_id());
                        ids.insert(jump.into(), made.id.clone());
                        out.hosts.push(made);
                        ids[jump].clone()
                    }
                };
                route.push(HostStop::Jump { host_id });
            }
        } else if let Some(command) = get("proxycommand").filter(|c| !c.eq_ignore_ascii_case("none")) {
            match cloudflare_hostname(command, &address) {
                Some(hostname) => route.push(HostStop::Cloudflare {
                    hostname,
                    token_id: None,
                }),
                None => out.notes.push(format!(
                    "{name}: its ProxyCommand is not supported, so its route is direct."
                )),
            }
        }
        let sign_in = get("identityfile").map_or(SignIn::Automatic, |file| {
            let path = file.replace("%d", "~").replacen('~', &home.to_string_lossy(), 1);
            SignIn::Key { path }
        });
        out.hosts.push(Host {
            id: ids[name].clone(),
            name: name.into(),
            address,
            port: get("port").and_then(|p| p.parse().ok()).unwrap_or(22),
            user: get("user").unwrap_or_default().into(),
            group: Group::Other,
            sign_in,
            route,
            on_connect: String::new(),
            forwards: vec![],
        });
    }
    out
}

fn parse(path: &Path, home: &Path, blocks: &mut Vec<Block>, notes: &mut Vec<String>, depth: u8) {
    let Ok(text) = fs::read_to_string(path) else {
        if depth == 0 {
            notes.push(format!("There is no SSH config at {}.", path.display()));
        }
        return;
    };
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(|c: char| c.is_whitespace() || c == '=') else {
            continue;
        };
        let value = value
            .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
            .trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        match key.to_ascii_lowercase().as_str() {
            "host" => {
                let patterns = value
                    .split_whitespace()
                    .map(|p| p.trim_matches('"').to_string())
                    .collect();
                blocks.push(Block {
                    patterns,
                    values: vec![],
                });
            }
            // Its conditions depend on the moment, so nothing in it can be imported.
            "match" => blocks.push(Block {
                patterns: vec![],
                values: vec![],
            }),
            "include" if depth < 8 => {
                for file in value.split_whitespace().flat_map(|f| expand(f, home)) {
                    parse(&file, home, blocks, notes, depth + 1);
                }
            }
            key => blocks.last_mut().unwrap().values.push((key.into(), value.into())),
        }
    }
}

/// Finds the files an Include names. Wildcards work in the last part of the path.
fn expand(pattern: &str, home: &Path) -> Vec<PathBuf> {
    let full = match pattern.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => home.join(".ssh").join(pattern),
    };
    let (Some(dir), Some(name)) = (full.parent(), full.file_name().and_then(|n| n.to_str())) else {
        return vec![];
    };
    if !name.contains(['*', '?']) {
        return vec![full];
    }
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| wildcard(name.as_bytes(), n.as_bytes()))
        })
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

fn matches(patterns: &[String], name: &str) -> bool {
    let hit = |p: &str| wildcard(p.as_bytes(), name.as_bytes());
    !patterns.iter().any(|p| p.strip_prefix('!').is_some_and(hit)) && patterns.iter().any(|p| hit(p))
}

fn wildcard(pattern: &[u8], text: &[u8]) -> bool {
    match (pattern.first(), text.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            wildcard(&pattern[1..], text) || (!text.is_empty() && wildcard(pattern, &text[1..]))
        }
        (Some(b'?'), Some(_)) => wildcard(&pattern[1..], &text[1..]),
        (Some(a), Some(b)) if a == b => wildcard(&pattern[1..], &text[1..]),
        _ => false,
    }
}

/// Turns `user@host:port` into a host of its own.
fn jump_host(text: &str, id: String) -> Host {
    let bare = text.strip_prefix("ssh://").unwrap_or(text);
    let (user, rest) = bare.rsplit_once('@').unwrap_or(("", bare));
    let (address, port) = match rest.rsplit_once(':') {
        Some((a, p)) if !a.contains(':') || a.ends_with(']') => (a, p.parse().unwrap_or(22)),
        _ => (rest, 22),
    };
    Host {
        id,
        name: text.into(),
        address: address.trim_matches(['[', ']']).into(),
        port,
        user: user.into(),
        group: Group::Other,
        sign_in: SignIn::Automatic,
        route: vec![],
        on_connect: String::new(),
        forwards: vec![],
    }
}

fn cloudflare_hostname(command: &str, address: &str) -> Option<String> {
    if !command.contains("cloudflared") || !command.contains("access") {
        return None;
    }
    let mut words = command.split_whitespace().map(|w| w.trim_matches(['"', '\'']));
    let found = loop {
        let word = words.next()?;
        if word == "--hostname" {
            break words.next()?;
        }
        if let Some(value) = word.strip_prefix("--hostname=") {
            break value;
        }
    };
    Some(found.replace("%h", address))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn import(files: &[(&str, &str)], existing: &[Host]) -> Imported {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(".ssh")).unwrap();
        for (name, text) in files {
            fs::write(home.path().join(".ssh").join(name), text).unwrap();
        }
        let next = Cell::new(0);
        let new_id = || {
            next.set(next.get() + 1);
            format!("new{}", next.get())
        };
        read(&home.path().join(".ssh/config"), home.path(), existing, new_id)
    }

    fn named<'a>(i: &'a Imported, name: &str) -> &'a Host {
        i.hosts
            .iter()
            .find(|h| h.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn the_first_value_wins_and_wildcards_fill_the_gaps() {
        let i = import(
            &[(
                "config",
                "Host web db\n  User deploy\nHost web\n  HostName 203.0.113.9\n  Port=2200\n  User ignored\nHost *\n  User nobody\n  IdentityFile ~/.ssh/work\n",
            )],
            &[],
        );
        let web = named(&i, "web");
        assert_eq!(
            (web.address.as_str(), web.port, web.user.as_str()),
            ("203.0.113.9", 2200, "deploy")
        );
        assert!(
            matches!(&web.sign_in, SignIn::Key { path } if path.starts_with('/') && path.ends_with("/.ssh/work"))
        );
        assert_eq!(named(&i, "db").address, "db");
        assert_eq!(i.hosts.len(), 2);
    }

    #[test]
    fn links_jump_hosts_and_creates_missing_ones() {
        let i = import(
            &[(
                "config",
                "Host db\n  ProxyJump bastion,root@edge.example.com:2222\nHost bastion\n  HostName 198.51.100.4\n",
            )],
            &[],
        );
        let edge = named(&i, "root@edge.example.com:2222");
        assert_eq!(
            (edge.address.as_str(), edge.port, edge.user.as_str()),
            ("edge.example.com", 2222, "root")
        );
        let ids = [&named(&i, "bastion").id, &edge.id];
        assert_eq!(
            named(&i, "db").route,
            ids.map(|id| HostStop::Jump { host_id: id.clone() })
        );
    }

    #[test]
    fn understands_the_cloudflare_command() {
        let i = import(
            &[(
                "config",
                "Host ssh.example.com\n  ProxyCommand /usr/local/bin/cloudflared access ssh --hostname %h\nHost odd\n  ProxyCommand nc %h %p\n",
            )],
            &[],
        );
        let stop = HostStop::Cloudflare {
            hostname: "ssh.example.com".into(),
            token_id: None,
        };
        assert_eq!(named(&i, "ssh.example.com").route, [stop]);
        assert_eq!(i.notes.len(), 1);
        assert!(i.notes[0].starts_with("odd:"));
    }

    #[test]
    fn follows_includes_and_skips_known_hosts() {
        let old = crate::store::tests::host("kept", vec![]);
        let files = [
            ("config", "Include conf_*\nHost kept\n"),
            ("conf_a", "Host extra\n  ProxyJump kept\n"),
            ("other", "Host no\n"),
        ];
        let i = import(&files, &[old]);
        assert_eq!(i.hosts.len(), 1);
        assert_eq!(
            named(&i, "extra").route,
            [HostStop::Jump {
                host_id: "kept".into()
            }]
        );
    }

    #[test]
    fn says_when_there_is_no_config() {
        assert!(import(&[], &[]).notes[0].starts_with("There is no SSH config"));
    }
}
