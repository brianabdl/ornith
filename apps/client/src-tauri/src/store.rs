use crate::model::{ForwardKind, Host, HostStop, Snippet};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Default, Serialize, Deserialize)]
struct File {
    version: u32,
    hosts: Vec<Host>,
}

/// The saved hosts, kept in one JSON file.
pub struct HostStore {
    path: PathBuf,
    hosts: Vec<Host>,
}

impl HostStore {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let hosts = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<File>(&bytes)?.hosts,
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        Ok(Self { path, hosts })
    }

    pub fn all(&self) -> &[Host] {
        &self.hosts
    }

    pub fn get(&self, id: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.id == id)
    }

    pub fn save(&mut self, host: Host) -> Result<(), String> {
        self.check(&host)?;
        let mut hosts = self.hosts.clone();
        match hosts.iter_mut().find(|h| h.id == host.id) {
            Some(old) => *old = host,
            None => hosts.push(host),
        }
        self.write(hosts)
    }

    pub fn add_all(&mut self, new: Vec<Host>) -> Result<(), String> {
        self.write([self.hosts.clone(), new].concat())
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        let uses = |h: &&Host| {
            h.route
                .iter()
                .any(|s| matches!(s, HostStop::Jump { host_id } if host_id == id))
        };
        if let Some(user) = self.hosts.iter().find(uses) {
            return Err(format!(
                "{} connects through this host. Change its route first.",
                user.name
            ));
        }
        self.write(self.hosts.iter().filter(|h| h.id != id).cloned().collect())
    }

    fn check(&self, host: &Host) -> Result<(), String> {
        let is_address =
            |a: &str| !a.is_empty() && !a.contains(|c: char| c.is_whitespace() || c.is_control());
        if host.name.trim().is_empty() {
            return Err("Give the host a name.".into());
        }
        if self.hosts.iter().any(|h| h.id != host.id && h.name == host.name) {
            return Err(format!("There is already a host called {}.", host.name));
        }
        if !is_address(&host.address) || host.port == 0 {
            return Err("Enter an address without spaces, and a port from 1 to 65535.".into());
        }
        for stop in &host.route {
            let good = match stop {
                HostStop::Jump { host_id } if *host_id == host.id => {
                    return Err("A host cannot be its own jump host.".into());
                }
                HostStop::Jump { host_id } => self.get(host_id).is_some(),
                HostStop::Socks5 { host, port } | HostStop::HttpProxy { host, port } => {
                    is_address(host) && *port != 0
                }
                HostStop::Cloudflare { hostname, .. } => is_address(hostname),
            };
            if !good {
                return Err("Fill in every stop on the route.".into());
            }
        }
        for forward in &host.forwards {
            if forward.bind_address.parse::<std::net::IpAddr>().is_err() {
                return Err(format!(
                    "{} is not an IP address to listen on.",
                    forward.bind_address
                ));
            }
            if forward.kind != ForwardKind::Socks && (!is_address(&forward.host) || forward.port == 0) {
                return Err("Give every forward the address and port it connects to.".into());
            }
        }
        Ok(())
    }

    fn write(&mut self, hosts: Vec<Host>) -> Result<(), String> {
        let file = File { version: 1, hosts };
        replace_file(&self.path, &serde_json::to_vec_pretty(&file).unwrap())
            .map_err(|e| format!("Could not save your hosts: {e}"))?;
        self.hosts = file.hosts;
        Ok(())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct SnippetFile {
    version: u32,
    snippets: Vec<Snippet>,
}

/// Saved commands, kept in their own JSON file beside the hosts.
pub struct SnippetStore {
    path: PathBuf,
    snippets: Vec<Snippet>,
}

impl SnippetStore {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let snippets = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<SnippetFile>(&bytes)?.snippets,
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        Ok(Self { path, snippets })
    }

    pub fn all(&self) -> &[Snippet] {
        &self.snippets
    }

    pub fn save(&mut self, snippet: Snippet) -> Result<(), String> {
        if snippet.name.trim().is_empty() || snippet.command.trim().is_empty() {
            return Err("Give the snippet a name and a command.".into());
        }
        if self
            .snippets
            .iter()
            .any(|s| s.id != snippet.id && s.name == snippet.name)
        {
            return Err(format!("There is already a snippet called {}.", snippet.name));
        }
        let mut snippets = self.snippets.clone();
        match snippets.iter_mut().find(|s| s.id == snippet.id) {
            Some(old) => *old = snippet,
            None => snippets.push(snippet),
        }
        self.write(snippets)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        self.write(self.snippets.iter().filter(|s| s.id != id).cloned().collect())
    }

    fn write(&mut self, snippets: Vec<Snippet>) -> Result<(), String> {
        let file = SnippetFile { version: 1, snippets };
        replace_file(&self.path, &serde_json::to_vec_pretty(&file).unwrap())
            .map_err(|e| format!("Could not save your snippets: {e}"))?;
        self.snippets = file.snippets;
        Ok(())
    }
}

/// Writes beside the old file first, so a crash never leaves half a file.
fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("part");
    let mut file = fs::File::create(&part)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    fs::rename(part, path)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{Group, SignIn};

    pub(crate) fn host(id: &str, route: Vec<HostStop>) -> Host {
        Host {
            id: id.into(),
            name: id.into(),
            address: format!("{id}.example.com"),
            port: 22,
            user: "deploy".into(),
            group: Group::Other,
            sign_in: SignIn::Automatic,
            route,
            on_connect: String::new(),
            forwards: vec![],
        }
    }

    #[test]
    fn keeps_hosts_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data/hosts.json");
        let mut store = HostStore::open(path.clone()).unwrap();
        store.save(host("bastion", vec![])).unwrap();
        store
            .save(host(
                "db",
                vec![HostStop::Jump {
                    host_id: "bastion".into(),
                }],
            ))
            .unwrap();
        assert_eq!(HostStore::open(path).unwrap().all(), store.all());
    }

    #[test]
    fn protects_a_jump_host_in_use() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = HostStore::open(dir.path().join("hosts.json")).unwrap();
        store.save(host("bastion", vec![])).unwrap();
        store
            .save(host(
                "db",
                vec![HostStop::Jump {
                    host_id: "bastion".into(),
                }],
            ))
            .unwrap();
        assert!(
            store
                .delete("bastion")
                .unwrap_err()
                .starts_with("db connects through")
        );
        store.delete("db").unwrap();
        store.delete("bastion").unwrap();
    }

    #[test]
    fn refuses_broken_hosts() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = HostStore::open(dir.path().join("hosts.json")).unwrap();
        assert!(
            store
                .save(host("a", vec![HostStop::Jump { host_id: "a".into() }]))
                .is_err()
        );
        assert!(
            store
                .save(host(
                    "a",
                    vec![HostStop::Jump {
                        host_id: "gone".into()
                    }]
                ))
                .is_err()
        );
        assert!(
            store
                .save(Host {
                    address: "two words".into(),
                    ..host("a", vec![])
                })
                .is_err()
        );
        assert!(store.all().is_empty());
    }

    #[test]
    fn does_not_replace_a_file_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hosts.json");
        fs::write(&path, "not json").unwrap();
        assert!(HostStore::open(path.clone()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "not json");
    }

    #[test]
    fn keeps_snippets_after_a_restart_and_refuses_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snippets.json");
        let snippet = |id: &str, name: &str| Snippet {
            id: id.into(),
            name: name.into(),
            command: "df -h /".into(),
        };
        let mut store = SnippetStore::open(path.clone()).unwrap();
        store.save(snippet("a", "Disk")).unwrap();
        assert!(store.save(snippet("b", "Disk")).is_err());
        assert!(store.save(snippet("c", " ")).is_err());
        assert_eq!(
            SnippetStore::open(path.clone()).unwrap().all(),
            [snippet("a", "Disk")]
        );
        store.delete("a").unwrap();
        assert!(SnippetStore::open(path).unwrap().all().is_empty());
    }
}
