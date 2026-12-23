mod files;
mod model;
mod plan;
mod problem;
mod sessions;
mod ssh_config;
mod store;

use model::{ForwardKind, Host, HostForward, Snippet};
use ornith_ssh::{Connection, Error, TrustStore};
use plan::{Missing, Plan, Secrets};
use problem::Problem;
use serde::Serialize;
use sessions::{Input, Sessions};
use std::sync::{Arc, Mutex};
use store::{HostStore, SnippetStore};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{Manager, State};

struct App {
    hosts: Mutex<HostStore>,
    snippets: Mutex<SnippetStore>,
    browsers: Arc<files::Browsers>,
    trust: Arc<TrustStore>,
    secrets: Mutex<Secrets>,
    sessions: Sessions,
}

type Ornith<'a> = State<'a, App>;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Step {
    stop: usize,
    milliseconds: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ended {
    /// Missing when the connection dropped instead of the shell finishing.
    code: Option<u32>,
}

#[tauri::command]
fn list_hosts(app: Ornith) -> Vec<Host> {
    app.hosts.lock().unwrap().all().to_vec()
}

#[tauri::command]
fn save_host(app: Ornith, mut host: Host) -> Result<Host, String> {
    if host.id.is_empty() {
        host.id = new_id();
    }
    host.name = host.name.trim().into();
    host.address = host.address.trim().into();
    app.hosts.lock().unwrap().save(host.clone())?;
    Ok(host)
}

#[tauri::command]
fn list_snippets(app: Ornith) -> Vec<Snippet> {
    app.snippets.lock().unwrap().all().to_vec()
}

#[tauri::command]
fn save_snippet(app: Ornith, mut snippet: Snippet) -> Result<Snippet, String> {
    if snippet.id.is_empty() {
        snippet.id = new_id();
    }
    snippet.name = snippet.name.trim().into();
    // Pasting must never run the command, so a trailing line break is dropped.
    snippet.command = snippet.command.trim_end_matches(['\r', '\n']).into();
    app.snippets.lock().unwrap().save(snippet.clone())?;
    Ok(snippet)
}

#[tauri::command]
fn delete_snippet(app: Ornith, id: String) -> Result<(), String> {
    app.snippets.lock().unwrap().delete(&id)
}

#[tauri::command]
fn delete_host(app: Ornith, id: String) -> Result<(), String> {
    app.hosts.lock().unwrap().delete(&id)
}

#[derive(Serialize)]
struct ImportResult {
    added: usize,
    notes: Vec<String>,
}

#[tauri::command]
fn import_ssh_config(app: Ornith) -> Result<ImportResult, String> {
    let home = std::env::home_dir().ok_or("Could not find your home folder.")?;
    let mut store = app.hosts.lock().unwrap();
    let found = ssh_config::read(&home.join(".ssh/config"), &home, store.all(), new_id);
    let added = found.hosts.len();
    store.add_all(found.hosts)?;
    Ok(ImportResult {
        added,
        notes: found.notes,
    })
}

/// Keeps a password, passphrase or token until the app quits.
#[tauri::command]
fn remember_secret(app: Ornith, key: String, value: String) {
    app.secrets.lock().unwrap().insert(key, value);
}

#[tauri::command]
fn trust_server(app: Ornith, host: String, port: u16, key: String) -> Result<(), String> {
    app.trust.trust(&host, port, &key).map_err(|e| e.to_string())
}

/// Hosts opened from the palette without saving carry an id with this prefix.
const UNSAVED: &str = "quick:";

/// The saved version of `given`, or `given` itself when it was never saved.
fn current(app: &App, given: Host) -> Result<Host, Problem> {
    match app.hosts.lock().unwrap().get(&given.id) {
        Some(saved) => Ok(saved.clone()),
        None if given.id.starts_with(UNSAVED) => Ok(given),
        None => Err(Problem::new("This host was deleted", "")),
    }
}

fn make_plan(app: &App, host: &Host) -> Result<Plan, Problem> {
    let hosts = app.hosts.lock().unwrap();
    let secrets = app.secrets.lock().unwrap();
    plan::plan(host, |id| hosts.get(id).cloned(), &secrets).map_err(|missing| match missing {
        Missing::Host => Problem::new("A jump host on this route was deleted", "Edit the route."),
        Missing::Token { key, hostname } => {
            Problem::needs_secret(key, format!("Service token secret for {hostname}"))
        }
    })
}

fn reporter(steps: &Channel<Step>) -> impl FnMut(ornith_ssh::Progress) + '_ {
    |p| {
        let _ = steps.send(Step {
            stop: p.stop,
            milliseconds: p.took.as_millis() as u64,
        });
    }
}

async fn reach(app: &App, plan: &Plan, steps: &Channel<Step>) -> Result<Connection, Problem> {
    ornith_ssh::connect(&plan.route, &app.trust, reporter(steps))
        .await
        .map_err(|(stop, error)| failed(app, plan, stop, error))
}

/// Turns a failed stop into a problem, and forgets a secret that was refused.
fn failed(app: &App, plan: &Plan, stop: usize, error: Error) -> Problem {
    // Forget a wrong secret, so the next try asks again.
    if let Error::SignInRefused { .. } = error
        && let Some(id) = &plan.hosts[stop]
    {
        app.secrets.lock().unwrap().remove(&plan::password_key(id));
    }
    if let Error::Route(ornith_ssh::RouteError::CloudflareDenied(_)) = error {
        app.secrets
            .lock()
            .unwrap()
            .retain(|key, _| !key.starts_with("token:"));
    }
    Problem::at(plan, stop, error)
}

#[tauri::command]
async fn test_route(app: Ornith<'_>, host: Host, steps: Channel<Step>) -> Result<(), Problem> {
    let plan = make_plan(&app, &current(&app, host)?)?;
    reach(&app, &plan, &steps).await?.close().await;
    Ok(())
}

/// Tests the first `count` stops of a host as it stands in the host form, saved or not.
#[tauri::command]
async fn test_stops(app: Ornith<'_>, host: Host, count: usize, steps: Channel<Step>) -> Result<(), Problem> {
    let plan = make_plan(&app, &host)?;
    ornith_ssh::test_stops(&plan.route, count, &app.trust, reporter(&steps))
        .await
        .map_err(|(stop, error)| failed(&app, &plan, stop, error))
}

/// Connects and opens a shell. The interface picks the session's id, so it can also
/// close a session that is still connecting.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn open_session(
    app: Ornith<'_>,
    session: String,
    host: Host,
    columns: u32,
    rows: u32,
    steps: Channel<Step>,
    output: Channel<InvokeResponseBody>,
    ended: Channel<Ended>,
) -> Result<Vec<Forwarding>, Problem> {
    let host = current(&app, host)?;
    let plan = make_plan(&app, &host)?;
    let first = host.on_connect;
    let last = plan.route.stops.len();
    let (live, inbox) = app.sessions.start(&session);
    let opening = async {
        let connection = reach(&app, &plan, &steps).await?;
        let shell = ornith_ssh::open_shell(&connection, columns, rows, &first).await;
        let (reader, writer) = shell.map_err(|e| Problem::at(&plan, last, e))?;
        Ok((connection, reader, writer))
    };
    let opened = tokio::select! {
        opened = opening => opened,
        () = live.closed() => Err(Problem::new("Closed", "")),
    };
    let (connection, reader, writer) = match opened {
        Ok(parts) => parts,
        Err(problem) => {
            app.sessions.close(&session);
            return Err(problem);
        }
    };
    // A forward that cannot start is reported beside the session; the shell still opens.
    let mut running = vec![];
    let mut forwarding = vec![];
    for saved in &host.forwards {
        match start_forward(&connection, saved).await {
            Ok(forward) => {
                forwarding.push(Forwarding::of(saved, Some(forward.listening.to_string()), None));
                running.push(forward);
            }
            Err(problem) => forwarding.push(Forwarding::of(saved, None, Some(problem.title))),
        }
    }

    let connection = Arc::new(connection);
    app.browsers.add(&session, connection.clone());
    let (sessions, browsers) = (app.sessions.clone(), app.browsers.clone());
    tauri::async_runtime::spawn(async move {
        let draw = |bytes| {
            let _ = output.send(InvokeResponseBody::Raw(bytes));
        };
        let code = sessions::run(&live, connection, reader, writer, inbox, draw).await;
        drop(running);
        browsers.remove(&session);
        sessions.close(&session);
        let _ = ended.send(Ended { code });
    });
    Ok(forwarding)
}

#[tauri::command]
async fn list_files(app: Ornith<'_>, session: String, path: String) -> Result<files::Listing, Problem> {
    files::list(&app.browsers, &session, &path).await
}

#[tauri::command]
async fn make_folder(app: Ornith<'_>, session: String, path: String) -> Result<(), Problem> {
    let browser = app.browsers.files(&session).await?;
    browser
        .get()
        .make_folder(&path)
        .await
        .map_err(files::failed("make the folder"))
}

#[tauri::command]
async fn rename_file(app: Ornith<'_>, session: String, from: String, to: String) -> Result<(), Problem> {
    let browser = app.browsers.files(&session).await?;
    browser
        .get()
        .rename(&from, &to)
        .await
        .map_err(files::failed("rename it"))
}

#[tauri::command]
async fn delete_file(app: Ornith<'_>, session: String, path: String) -> Result<(), Problem> {
    let browser = app.browsers.files(&session).await?;
    browser
        .get()
        .delete(&path)
        .await
        .map_err(files::failed("delete it"))
}

#[tauri::command]
async fn upload_file(
    app: Ornith<'_>,
    session: String,
    local: std::path::PathBuf,
    folder: String,
    progress: Channel<files::Progress>,
) -> Result<String, Problem> {
    files::upload(&app.browsers, &session, local, &folder, progress).await
}

#[tauri::command]
async fn download_file(
    app: Ornith<'_>,
    session: String,
    remote: String,
    local: std::path::PathBuf,
    progress: Channel<files::Progress>,
) -> Result<(), Problem> {
    files::download(&app.browsers, &session, &remote, local, progress).await
}

/// How a saved forward went when its session opened.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Forwarding {
    kind: ForwardKind,
    /// Where it listens, once it does.
    listening: Option<String>,
    /// Where connections go: `host:port`, or empty for SOCKS.
    to: String,
    problem: Option<String>,
}

impl Forwarding {
    fn of(saved: &HostForward, listening: Option<String>, problem: Option<String>) -> Self {
        let to = match saved.kind {
            ForwardKind::Socks => String::new(),
            _ => format!("{}:{}", saved.host, saved.port),
        };
        Self {
            kind: saved.kind,
            listening,
            to,
            problem,
        }
    }
}

async fn start_forward(connection: &Connection, saved: &HostForward) -> Result<ornith_ssh::Forward, Problem> {
    let refused = |e: String| Problem::new(e, "");
    let ip: std::net::IpAddr = saved
        .bind_address
        .parse()
        .map_err(|_| refused(format!("{} is not an IP address", saved.bind_address)))?;
    let kind = match saved.kind {
        ForwardKind::Local => ornith_ssh::ForwardKind::Local {
            host: saved.host.clone(),
            port: saved.port,
        },
        ForwardKind::Remote => ornith_ssh::ForwardKind::Remote {
            host: saved.host.clone(),
            port: saved.port,
        },
        ForwardKind::Socks => ornith_ssh::ForwardKind::Socks,
    };
    ornith_ssh::forward(connection, kind, (ip, saved.bind_port).into())
        .await
        .map_err(|e| match e {
            Error::ForwardRefused(place) => refused(format!("Could not listen on {place}")),
            e => refused(e.to_string()),
        })
}

// These run one after another on the main thread, which keeps typed text in order.

#[tauri::command]
fn type_text(app: Ornith, session: &str, text: String) {
    if let Some(s) = app.sessions.get(session) {
        s.send(Input::Data(text));
    }
}

#[tauri::command]
fn resize(app: Ornith, session: &str, columns: u32, rows: u32) {
    if let Some(s) = app.sessions.get(session) {
        s.send(Input::Resize(columns, rows));
    }
}

/// The interface has drawn this many bytes, so more can be read from the server.
#[tauri::command]
fn drawn(app: Ornith, session: &str, bytes: usize) {
    if let Some(s) = app.sessions.get(session) {
        s.drawn(bytes);
    }
}

#[tauri::command]
fn close_session(app: Ornith, session: &str) {
    app.sessions.close(session);
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let system = std::env::home_dir().map(|home| home.join(".ssh/known_hosts"));
            app.manage(App {
                hosts: Mutex::new(HostStore::open(data.join("hosts.json"))?),
                snippets: Mutex::new(SnippetStore::open(data.join("snippets.json"))?),
                browsers: Arc::default(),
                trust: Arc::new(TrustStore::new(data.join("known_hosts"), system)),
                secrets: Mutex::default(),
                sessions: Sessions::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_hosts,
            save_host,
            delete_host,
            import_ssh_config,
            remember_secret,
            trust_server,
            test_route,
            list_snippets,
            save_snippet,
            delete_snippet,
            open_session,
            test_stops,
            list_files,
            make_folder,
            rename_file,
            delete_file,
            upload_file,
            download_file,
            type_text,
            resize,
            drawn,
            close_session,
        ])
        .run(tauri::generate_context!())
        .expect("Ornith could not start");
}
