//! Files on the server, over SFTP on the same connection as the shell.

use crate::{Connection, Error};
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::StatusCode;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Transfers report progress at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);
const CHUNK: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    File,
    Link,
    Other,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    /// Seconds since 1970, when the server says.
    pub modified: Option<u32>,
}

/// An SFTP session. Paths are the server's, written with `/`.
pub struct Files(SftpSession);

/// Starts SFTP on `connection`. Fails when the server has no SFTP subsystem.
pub async fn open_files(connection: &Connection) -> Result<Files, Error> {
    let channel = connection.target.channel_open_session().await?;
    channel.request_subsystem(true, "sftp").await?;
    let session = SftpSession::new(channel.into_stream())
        .await
        .map_err(files_error)?;
    session.set_timeout(30);
    Ok(Files(session))
}

fn files_error(error: SftpError) -> Error {
    Error::Files(match error {
        SftpError::Status(status) => match status.status_code {
            StatusCode::NoSuchFile => "it does not exist".into(),
            StatusCode::PermissionDenied => "permission denied".into(),
            _ if status.error_message.is_empty() => format!("{:?}", status.status_code),
            _ => status.error_message,
        },
        error => error.to_string(),
    })
}

/// Joins a folder and a name the way the server writes paths.
pub fn join(folder: &str, name: &str) -> String {
    if folder.ends_with('/') {
        format!("{folder}{name}")
    } else {
        format!("{folder}/{name}")
    }
}

impl Files {
    /// The full path of `path`; `.` is the user's home folder.
    pub async fn resolve(&self, path: &str) -> Result<String, Error> {
        self.0.canonicalize(path).await.map_err(files_error)
    }

    /// Folders first, then files, each by name.
    pub async fn list(&self, folder: &str) -> Result<Vec<Entry>, Error> {
        let mut entries: Vec<Entry> = self
            .0
            .read_dir(folder)
            .await
            .map_err(files_error)?
            .map(|e| {
                let meta = e.metadata();
                let kind = if meta.is_dir() {
                    EntryKind::Folder
                } else if meta.is_regular() {
                    EntryKind::File
                } else if meta.is_symlink() {
                    EntryKind::Link
                } else {
                    EntryKind::Other
                };
                Entry {
                    name: e.file_name(),
                    kind,
                    size: meta.size.unwrap_or(0),
                    modified: meta.mtime,
                }
            })
            .filter(|e| e.name != "." && e.name != "..")
            .collect();
        entries.sort_by(|a, b| {
            (a.kind != EntryKind::Folder, a.name.to_lowercase())
                .cmp(&(b.kind != EntryKind::Folder, b.name.to_lowercase()))
        });
        Ok(entries)
    }

    pub async fn exists(&self, path: &str) -> Result<bool, Error> {
        self.0.try_exists(path).await.map_err(files_error)
    }

    pub async fn make_folder(&self, path: &str) -> Result<(), Error> {
        self.0.create_dir(path).await.map_err(files_error)
    }

    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        if self.exists(to).await? {
            return Err(Error::Files(format!("{to} already exists")));
        }
        self.0.rename(from, to).await.map_err(files_error)
    }

    /// Deletes a file, or a folder with everything in it. Links are removed, never followed.
    pub async fn delete(&self, path: &str) -> Result<(), Error> {
        let meta = self.0.symlink_metadata(path).await.map_err(files_error)?;
        if !meta.is_dir() {
            return self.0.remove_file(path).await.map_err(files_error);
        }
        let mut folders = vec![path.to_owned()];
        let mut order = vec![];
        while let Some(folder) = folders.pop() {
            for entry in self.list(&folder).await? {
                let inside = join(&folder, &entry.name);
                match entry.kind {
                    EntryKind::Folder => folders.push(inside),
                    _ => self.0.remove_file(inside).await.map_err(files_error)?,
                }
            }
            order.push(folder);
        }
        for folder in order.into_iter().rev() {
            self.0.remove_dir(folder).await.map_err(files_error)?;
        }
        Ok(())
    }

    /// Copies a local file to `remote`. It is written under a temporary name and
    /// renamed when complete, so a failed upload never leaves half a file behind.
    pub async fn upload(
        &self,
        local: &Path,
        remote: &str,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<(), Error> {
        let mut source = tokio::fs::File::open(local).await?;
        let total = source.metadata().await?.len();
        let part = format!("{remote}.ornith-part");
        let mut target = self.0.create(&part).await.map_err(files_error)?;
        let copied = copy(&mut source, &mut target, total, &mut progress).await;
        let closed = target.shutdown().await;
        if let Err(e) = copied.and(closed.map_err(Error::from)) {
            let _ = self.0.remove_file(&part).await;
            return Err(e);
        }
        if self.exists(remote).await? {
            self.0.remove_file(remote).await.map_err(files_error)?;
        }
        self.0.rename(&part, remote).await.map_err(files_error)
    }

    /// Copies `remote` to a local file, with the same temporary name as uploads.
    pub async fn download(
        &self,
        remote: &str,
        local: &Path,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<(), Error> {
        let mut source = self.0.open(remote).await.map_err(files_error)?;
        let total = source.metadata().await.map_err(files_error)?.size.unwrap_or(0);
        let mut part = local.as_os_str().to_owned();
        part.push(".ornith-part");
        let mut target = tokio::fs::File::create(&part).await?;
        let copied = copy(&mut source, &mut target, total, &mut progress).await;
        let flushed = target.sync_all().await;
        if let Err(e) = copied.and(flushed.map_err(Error::from)) {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(e);
        }
        tokio::fs::rename(&part, local).await?;
        Ok(())
    }

    pub async fn close(&self) {
        let _ = self.0.close().await;
    }
}

async fn copy(
    from: &mut (impl tokio::io::AsyncRead + Unpin),
    to: &mut (impl tokio::io::AsyncWrite + Unpin),
    total: u64,
    progress: &mut impl FnMut(u64, u64),
) -> Result<(), Error> {
    let mut buffer = vec![0; CHUNK];
    let mut done = 0;
    let mut told = Instant::now();
    progress(0, total);
    loop {
        let n = from.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        to.write_all(&buffer[..n]).await?;
        done += n as u64;
        if told.elapsed() >= PROGRESS_EVERY {
            progress(done, total);
            told = Instant::now();
        }
    }
    to.flush().await?;
    progress(done, total.max(done));
    Ok(())
}
