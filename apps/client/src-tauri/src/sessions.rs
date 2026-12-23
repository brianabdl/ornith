use ornith_ssh::{Connection, Output, ShellReader, ShellWriter};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, mpsc};

/// Stop reading from the server while this much output is still waiting to be drawn.
const MAX_WAITING: usize = 1024 * 1024;
const MAX_BATCH: usize = 32 * 1024;

pub enum Input {
    Data(String),
    Resize(u32, u32),
}

/// What the rest of the app holds on to for one session.
#[derive(Clone)]
pub struct Session {
    input: mpsc::UnboundedSender<Input>,
    closed: Arc<Notify>,
    waiting: Arc<AtomicUsize>,
    drawn: Arc<Notify>,
}

pub struct Inbox(mpsc::UnboundedReceiver<Input>);

#[derive(Clone, Default)]
pub struct Sessions(Arc<Mutex<HashMap<String, Session>>>);

impl Sessions {
    pub fn start(&self, id: &str) -> (Session, Inbox) {
        let (input, inbox) = mpsc::unbounded_channel();
        let session = Session {
            input,
            closed: Arc::new(Notify::new()),
            waiting: Arc::default(),
            drawn: Arc::new(Notify::new()),
        };
        self.0.lock().unwrap().insert(id.into(), session.clone());
        (session, Inbox(inbox))
    }

    pub fn get(&self, id: &str) -> Option<Session> {
        self.0.lock().unwrap().get(id).cloned()
    }

    /// Ends a session, even one that is still connecting.
    pub fn close(&self, id: &str) {
        if let Some(session) = self.0.lock().unwrap().remove(id) {
            session.closed.notify_one();
        }
    }
}

impl Session {
    pub fn send(&self, input: Input) {
        let _ = self.input.send(input);
    }

    pub fn drawn(&self, bytes: usize) {
        let _ = self.waiting.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            Some(n.saturating_sub(bytes))
        });
        self.drawn.notify_one();
    }

    pub async fn closed(&self) {
        self.closed.notified().await
    }
}

/// Moves data both ways until the shell ends, the connection drops or the user closes it.
/// Returns the exit code, when the server gave one.
pub async fn run(
    session: &Session,
    connection: Arc<Connection>,
    mut reader: ShellReader,
    writer: ShellWriter,
    mut inbox: Inbox,
    draw: impl Fn(Vec<u8>),
) -> Option<u32> {
    let typing = async {
        while let Some(input) = inbox.0.recv().await {
            let sent = match input {
                Input::Data(text) => writer.write(text.into_bytes()).await,
                Input::Resize(columns, rows) => writer.resize(columns, rows).await,
            };
            if sent.is_err() {
                break;
            }
        }
        // The reader notices a lost connection and reports it.
        std::future::pending::<()>().await
    };
    let showing = async {
        loop {
            while session.waiting.load(Ordering::Acquire) > MAX_WAITING {
                session.drawn.notified().await;
            }
            let mut batch = match reader.next().await {
                Output::Data(data) => data,
                Output::Ended(code) => return code,
            };
            // Take whatever else has already arrived. While the window is still drawing
            // earlier output, also wait for more: hundreds of small messages a second
            // stall the window, while a few large ones do not. An idle window still
            // gets each typed letter at once.
            let mut ended = None;
            while batch.len() < MAX_BATCH && ended.is_none() {
                let busy = session.waiting.load(Ordering::Acquire) > 0;
                tokio::select! {
                    biased;
                    more = reader.next() => match more {
                        Output::Data(data) => batch.extend(data),
                        Output::Ended(code) => ended = Some(code),
                    },
                    () = session.drawn.notified(), if busy => {}
                    () = std::future::ready(()), if !busy => break,
                }
            }
            session.waiting.fetch_add(batch.len(), Ordering::AcqRel);
            draw(batch);
            if let Some(code) = ended {
                return code;
            }
        }
    };
    let code = tokio::select! {
        code = showing => code,
        () = typing => None,
        () = session.closed() => None,
    };
    connection.close().await;
    code
}
