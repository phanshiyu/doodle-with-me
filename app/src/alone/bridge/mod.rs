//! `doodle-with-me serve`: the tools over HTTP, for computers where Claude Code may only reach a
//! server at an address of its own and not start one.
//!
//! It is a door, not a second app: each agent that says hello gets an app of its own, started as
//! Claude Code would have started it, in the agent's folder. Lines go in and answers come out. Who
//! the agent is, the computer itself says: the process at the other end of the connection.
//!
//! The tools can open a call, so the door listens on this computer only, wants the secret, and
//! turns away anything a web page could send.

mod caller;

use std::collections::HashMap;
use std::convert::Infallible;
use std::ffi::OsString;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use futures_core::Stream;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{mpsc, oneshot};

use caller::Caller;

const SESSION: &str = "mcp-session-id";
/// The longest message the agent may send.
const MOST_BODY: usize = 1 << 20;
/// Lines on their way into one app.
const MOST_LINES: usize = 64;
/// Claude Code gives up on a silent answer after a minute, and `listen` may wait longer.
const SIGN_OF_LIFE: Duration = Duration::from_secs(10);
/// How often the agents are looked after.
const ROUND: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) port: u16,
    /// The file that holds the secret.
    pub(crate) token: PathBuf,
    /// What each app is started with.
    pub(crate) app: Vec<OsString>,
}

/// Answers still to come, by the request's id.
type Waiting = Arc<Mutex<HashMap<String, oneshot::Sender<String>>>>;

/// One agent and the app that is its own. The app goes when this does: its input ends.
struct Agent {
    process: u32,
    lines: mpsc::Sender<String>,
    waiting: Waiting,
}

struct Door {
    token: String,
    hosts: [String; 2],
    program: PathBuf,
    app: Vec<OsString>,
    agents: Mutex<HashMap<String, Arc<Agent>>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failure(id: &Value, code: i32, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

/// One answer as a stream, so that signs of life can go ahead of it.
struct Answer {
    id: Value,
    coming: Option<oneshot::Receiver<String>>,
}

impl Stream for Answer {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let Some(coming) = self.coming.as_mut() else {
            return Poll::Ready(None);
        };
        match Pin::new(coming).poll(context) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(line) => {
                self.coming = None;
                let line = line.unwrap_or_else(|_| failure(&self.id, -32000, "the app is gone"));
                Poll::Ready(Some(Ok(Event::default().data(line))))
            }
        }
    }
}

fn text(status: StatusCode, words: &'static str) -> Response {
    (status, words).into_response()
}

fn as_json(line: String) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json")],
        Body::from(line),
    )
        .into_response()
}

impl Door {
    /// Why this request is turned away, if it is.
    fn refuses(&self, headers: &HeaderMap) -> Option<Response> {
        let said = |name| headers.get(name).and_then(|value| value.to_str().ok());
        // A name that somebody pointed at this computer, or a web page.
        if !said(header::HOST).is_some_and(|host| self.hosts.iter().any(|ours| ours == host))
            || headers.contains_key(header::ORIGIN)
        {
            return Some(text(StatusCode::FORBIDDEN, "not from there"));
        }
        let given = said(header::AUTHORIZATION)
            .and_then(|value| value.strip_prefix("Bearer "))
            .unwrap_or_default();
        let known: bool = given.as_bytes().ct_eq(self.token.as_bytes()).into();
        (!known).then(|| text(StatusCode::UNAUTHORIZED, "the secret is missing or wrong"))
    }

    fn agent(&self, headers: &HeaderMap) -> Option<Arc<Agent>> {
        let session = headers.get(SESSION)?.to_str().ok()?;
        locked(&self.agents).get(session).cloned()
    }

    /// Starts an app for this agent, as the agent itself would have.
    fn start(self: &Arc<Self>, caller: &Caller) -> io::Result<(String, Arc<Agent>)> {
        let mut child = Command::new(&self.program)
            .args(&self.app)
            .arg("--agent")
            .arg(caller.process.to_string())
            .current_dir(&caller.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("the app has no input or output"));
        };
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).map_err(io::Error::other)?;
        let session = bytes.map(|byte| format!("{byte:02x}")).concat();
        let (lines, going_in) = mpsc::channel(MOST_LINES);
        let waiting = Waiting::default();
        tokio::spawn(write(input, going_in));
        let agent = Arc::new(Agent {
            process: caller.process,
            lines,
            waiting: Arc::clone(&waiting),
        });
        locked(&self.agents).insert(session.clone(), Arc::clone(&agent));
        tokio::spawn(read(
            Arc::clone(self),
            session.clone(),
            child,
            output,
            waiting,
        ));
        Ok((session, agent))
    }

    /// Lets go of agents whose process has ended.
    async fn look_after(self: Arc<Self>) {
        loop {
            tokio::time::sleep(ROUND).await;
            let all: Vec<(String, u32)> = locked(&self.agents)
                .iter()
                .map(|(session, agent)| (session.clone(), agent.process))
                .collect();
            for (session, process) in all {
                if !caller::runs(process).await {
                    locked(&self.agents).remove(&session);
                }
            }
        }
    }
}

async fn write(mut input: ChildStdin, mut lines: mpsc::Receiver<String>) {
    while let Some(mut line) = lines.recv().await {
        line.push('\n');
        if input.write_all(line.as_bytes()).await.is_err() {
            return;
        }
    }
}

async fn read(
    door: Arc<Door>,
    session: String,
    mut child: Child,
    output: ChildStdout,
    waiting: Waiting,
) {
    let mut lines = BufReader::new(output).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let id = serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|message| message.get("id").map(Value::to_string));
        let asked = id.and_then(|id| locked(&waiting).remove(&id));
        if let Some(asked) = asked {
            // Whoever asked may have gone.
            asked.send(line).ok();
        }
    }
    locked(&door.agents).remove(&session);
    // Whoever still waits hears that the app is gone.
    locked(&waiting).clear();
    child.wait().await.ok();
}

/// One message from an agent.
async fn message(
    State(door): State<Arc<Door>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Some(refused) = door.refuses(&headers) {
        return refused;
    }
    let Ok(message) = serde_json::from_slice::<Value>(&body) else {
        return text(StatusCode::BAD_REQUEST, "not JSON");
    };
    let method = message.get("method").and_then(Value::as_str);
    let id = message.get("id").filter(|_| method.is_some()).cloned();
    let hello = method == Some("initialize");
    let (session, agent) = if hello {
        let Some(caller) = caller::at(peer).await else {
            return text(StatusCode::FORBIDDEN, "cannot tell which program this is");
        };
        match door.start(&caller) {
            Ok((session, agent)) => (Some(session), agent),
            Err(error) => {
                tracing::error!(%error, "an app could not be started");
                return text(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "the app could not be started",
                );
            }
        }
    } else if let Some(agent) = door.agent(&headers) {
        (None, agent)
    } else if headers.contains_key(SESSION) {
        // The agent then says hello again.
        return text(StatusCode::NOT_FOUND, "that session is over");
    } else {
        return id.map_or_else(
            || text(StatusCode::BAD_REQUEST, "say hello first"),
            |id| as_json(failure(&id, -32601, "say hello first")),
        );
    };
    if method == Some("notifications/cancelled")
        && let Some(cancelled) = message.pointer("/params/requestId")
    {
        locked(&agent.waiting).remove(&cancelled.to_string());
    }
    let coming = id.as_ref().map(|id| {
        let (asked, coming) = oneshot::channel();
        locked(&agent.waiting).insert(id.to_string(), asked);
        coming
    });
    // Written again, so that it is one line whatever it was.
    if agent.lines.send(message.to_string()).await.is_err() {
        return text(StatusCode::NOT_FOUND, "that session is over");
    }
    let (Some(id), Some(coming)) = (id, coming) else {
        return StatusCode::ACCEPTED.into_response();
    };
    if let Some(session) = session {
        let line = coming
            .await
            .unwrap_or_else(|_| failure(&id, -32000, "the app is gone"));
        return ([(SESSION, session)], as_json(line)).into_response();
    }
    let answer = Answer {
        id,
        coming: Some(coming),
    };
    Sse::new(answer)
        .keep_alive(KeepAlive::new().interval(SIGN_OF_LIFE))
        .into_response()
}

async fn goodbye(State(door): State<Arc<Door>>, headers: HeaderMap) -> Response {
    if let Some(refused) = door.refuses(&headers) {
        return refused;
    }
    if let Some(session) = headers.get(SESSION).and_then(|value| value.to_str().ok()) {
        locked(&door.agents).remove(session);
    }
    StatusCode::NO_CONTENT.into_response()
}

/// Serves until the process is told to stop.
pub(crate) async fn run(options: Options) -> io::Result<()> {
    let token = std::fs::read_to_string(&options.token)?.trim().to_owned();
    if token.len() < 32 {
        return Err(io::Error::other("the secret is too short"));
    }
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, options.port)).await?;
    let port = listener.local_addr()?.port();
    let door = Arc::new(Door {
        token,
        hosts: [format!("127.0.0.1:{port}"), format!("localhost:{port}")],
        program: std::env::current_exe()?,
        app: options.app,
        agents: Mutex::default(),
    });
    tokio::spawn(Arc::clone(&door).look_after());
    tracing::info!(port, "the tools are at /mcp");
    let router = Router::new()
        .route("/mcp", post(message).delete(goodbye))
        .layer(DefaultBodyLimit::max(MOST_BODY))
        .with_state(door);
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
}
