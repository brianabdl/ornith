use crate::Error;
use russh::keys::known_hosts::known_host_keys_path;
use russh::keys::ssh_key::PublicKey;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

/// Remembers the host keys the user trusts.
///
/// Ornith writes only its own file. The system `known_hosts` is read as a fallback,
/// so servers already trusted there do not ask again, and is never changed.
#[derive(Debug)]
pub struct TrustStore {
    own: PathBuf,
    system: Option<PathBuf>,
}

impl TrustStore {
    pub fn new(own: PathBuf, system: Option<PathBuf>) -> Self {
        Self { own, system }
    }

    pub(crate) fn keys(&self, host: &str, port: u16) -> Result<Vec<PublicKey>, Error> {
        for path in std::iter::once(&self.own).chain(&self.system) {
            let found = known_host_keys_path(host, port, path).map_err(russh::Error::from)?;
            if !found.is_empty() {
                return Ok(found.into_iter().map(|(_, key)| key).collect());
            }
        }
        Ok(vec![])
    }

    /// Trusts `key` for this server, replacing whatever Ornith trusted before.
    pub fn trust(&self, host: &str, port: u16, key: &str) -> Result<(), Error> {
        let key = PublicKey::from_openssh(key)
            .and_then(|k| PublicKey::new(k.key_data().clone(), "").to_openssh())
            .map_err(|e| Error::Trust(std::io::Error::other(e)))?;
        let name = if port == 22 {
            host.to_string()
        } else {
            format!("[{host}]:{port}")
        };
        if name.contains(|c: char| c.is_whitespace() || c.is_control() || c == ',') {
            return Err(Error::Trust(std::io::ErrorKind::InvalidInput.into()));
        }
        self.replace(&name, &key).map_err(Error::Trust)
    }

    fn replace(&self, name: &str, key: &str) -> std::io::Result<()> {
        let old = match fs::read_to_string(&self.own) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        if let Some(dir) = self.own.parent() {
            fs::create_dir_all(dir)?;
        }
        let part = self.own.with_extension("part");
        let mut file = fs::File::create(&part)?;
        for line in old.lines().filter(|l| l.split(' ').next() != Some(name)) {
            writeln!(file, "{line}")?;
        }
        writeln!(file, "{name} {key}")?;
        file.sync_all()?;
        fs::rename(part, &self.own)
    }
}
