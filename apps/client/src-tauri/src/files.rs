//! File browsing for an open session, over SFTP on the session's own connection.

use crate::problem::Problem;
use ornith_ssh::{Connection, Entry, EntryKind, Files};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tokio::sync::OnceCell;

/// The connection of each open session, and its SFTP session once files are asked for.
#[derive(Default)]
pub struct Browsers(Mutex<HashMap<String, Arc<Browser>>>);

pub struct Browser {
    connection: Arc<Connection>,
    files: OnceCell<Files>,
}

impl Browsers {
    pub fn add(&self, session: &str, connection: Arc<Connection>) {
        let browser = Browser {
            connection,
            files: OnceCell::new(),
        };
        self.0.lock().unwrap().insert(session.into(), Arc::new(browser));
    }

    pub fn remove(&self, session: &str) {
        self.0.lock().unwrap().remove(session);
    }

    /// The SFTP session for `session`, started on first use.
    pub async fn files(&self, session: &str) -> Result<Arc<Browser>, Problem> {
        let browser = self.0.lock().unwrap().get(session).cloned();
        let browser =
            browser.ok_or_else(|| Problem::new("This session has ended", "Reconnect to see its files."))?;
        browser
            .files
            .get_or_try_init(|| ornith_ssh::open_files(&browser.connection))
            .await
            .map_err(|e| {
                Problem::new(
                    "This server does not offer file transfer",
                    format!("It refused SFTP: {e}. Ask its owner to enable the SFTP subsystem."),
                )
            })?;
        Ok(browser)
    }
}

impl Browser {
    pub fn get(&self) -> &Files {
        self.files.get().expect("opened by Browsers::files")
    }
}

pub fn failed(what: &str) -> impl Fn(ornith_ssh::Error) -> Problem + '_ {
    move |e| Problem::new(format!("Could not {what}"), capitalise(&e.to_string()))
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    path: String,
    entries: Vec<EntryOut>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryOut {
    name: String,
    kind: &'static str,
    size: u64,
    modified: Option<u32>,
}

impl From<Entry> for EntryOut {
    fn from(e: Entry) -> Self {
        let kind = match e.kind {
            EntryKind::Folder => "folder",
            EntryKind::File => "file",
            EntryKind::Link => "link",
            EntryKind::Other => "other",
        };
        Self {
            name: e.name,
            kind,
            size: e.size,
            modified: e.modified,
        }
    }
}

pub async fn list(browsers: &Browsers, session: &str, path: &str) -> Result<Listing, Problem> {
    let browser = browsers.files(session).await?;
    let files = browser.get();
    let path = files
        .resolve(if path.is_empty() { "." } else { path })
        .await
        .map_err(failed("open this folder"))?;
    let entries = files.list(&path).await.map_err(failed("open this folder"))?;
    Ok(Listing {
        path,
        entries: entries.into_iter().map(Into::into).collect(),
    })
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    done: u64,
    total: u64,
}

/// `Files` reports at most every 100 ms, so each report is sent on.
pub fn reporter(channel: Channel<Progress>) -> impl FnMut(u64, u64) {
    move |done, total| {
        let _ = channel.send(Progress { done, total });
    }
}

pub async fn upload(
    browsers: &Browsers,
    session: &str,
    local: PathBuf,
    folder: &str,
    progress: Channel<Progress>,
) -> Result<String, Problem> {
    let name = local
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Problem::new("Could not upload this file", "Its name cannot be read."))?
        .to_owned();
    if local.is_dir() {
        return Err(Problem::new(
            "Folders cannot be uploaded yet",
            "Upload the files inside it.",
        ));
    }
    let browser = browsers.files(session).await?;
    let remote = ornith_ssh::join(folder, &name);
    browser
        .get()
        .upload(&local, &remote, reporter(progress))
        .await
        .map_err(failed(&format!("upload {name}")))?;
    Ok(remote)
}

pub async fn download(
    browsers: &Browsers,
    session: &str,
    remote: &str,
    local: PathBuf,
    progress: Channel<Progress>,
) -> Result<(), Problem> {
    let browser = browsers.files(session).await?;
    let name = remote.rsplit('/').next().unwrap_or(remote);
    browser
        .get()
        .download(remote, &local, reporter(progress))
        .await
        .map_err(failed(&format!("download {name}")))
}
