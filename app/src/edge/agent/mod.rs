//! The MCP server the agent talks to: JSON-RPC, one message to a line.
//!
//! Calls overlap: a `say` is answered while a `listen` waits. Each call reaches the session in the
//! order it came in, so a cancel never overtakes what it cancels.

mod tools;

use std::collections::{HashMap, VecDeque};

use serde_json::{Value, json};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

use crate::app::session::Handle;

/// The protocol versions we speak, newest last.
const VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
/// The most calls in flight.
const MOST_RUNNING: usize = 32;
/// The most answered calls remembered, for a cancel that crosses its answer.
const MOST_DONE: usize = 8;

/// A call that has its result.
struct Finished {
    /// The request's id, as JSON.
    id: String,
    call: u64,
    result: Value,
}

struct Agent {
    session: Handle,
    /// Call numbers by request id.
    running: HashMap<String, u64>,
    done: VecDeque<(String, u64)>,
    calls: u64,
    results: mpsc::Sender<Finished>,
}

fn response(id: &Value, result: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

impl Agent {
    /// Deals with one line from the agent. Returns what to say back at once.
    async fn take(&mut self, line: &str) -> Option<Value> {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Some(error(&Value::Null, -32700, "not JSON"));
        };
        // Without a method it is a reply, and we ask nothing.
        let method = message.get("method")?.as_str()?;
        let params = message.get("params").unwrap_or(&Value::Null);
        let Some(id) = message.get("id") else {
            if method == "notifications/cancelled"
                && let Some(id) = params.get("requestId")
            {
                self.cancel(&id.to_string()).await;
            }
            return None;
        };
        match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str);
                let version = asked
                    .filter(|asked| VERSIONS.contains(asked))
                    .or_else(|| VERSIONS.last().copied());
                Some(response(
                    id,
                    &json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": {} },
                        "serverInfo": {
                            "name": "doodle-with-me",
                            "version": env!("CARGO_PKG_VERSION"),
                        },
                        "instructions": tools::INSTRUCTIONS,
                    }),
                ))
            }
            "ping" => Some(response(id, &json!({}))),
            "tools/list" => Some(response(id, &json!({ "tools": tools::list() }))),
            "tools/call" => self.call(id, params).await,
            _ => Some(error(id, -32601, "there is no such method")),
        }
    }

    async fn call(&mut self, id: &Value, params: &Value) -> Option<Value> {
        if self.running.len() >= MOST_RUNNING {
            return Some(error(id, -32000, "too many calls at once"));
        }
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let arguments = params.get("arguments").unwrap_or(&Value::Null);
        let asked = match tools::parse(name, arguments) {
            Ok(asked) => asked,
            Err(why) => return Some(response(id, &tools::failure(&why.to_string()))),
        };
        self.calls = self.calls.saturating_add(1);
        let call = self.calls;
        let key = id.to_string();
        self.running.insert(key.clone(), call);
        // Sent from here, so the session has it before anything we read next.
        let answer = tools::ask(&self.session, call, asked).await;
        let results = self.results.clone();
        tokio::spawn(async move {
            let result = answer.await;
            results
                .send(Finished {
                    id: key,
                    call,
                    result,
                })
                .await
                .ok();
        });
        None
    }

    async fn cancel(&mut self, id: &str) {
        let running = self.running.remove(id);
        let done = self
            .done
            .iter()
            .find(|(done, _)| done == id)
            .map(|(_, call)| *call);
        if let Some(call) = running.or(done) {
            self.session.cancel(call).await;
        }
    }

    /// The response for a finished call, unless it was cancelled.
    fn finished(&mut self, finished: &Finished) -> Option<Value> {
        // A cancelled call gets no answer.
        if self.running.get(&finished.id) != Some(&finished.call) {
            return None;
        }
        self.running.remove(&finished.id);
        if self.done.len() >= MOST_DONE {
            self.done.pop_front();
        }
        self.done.push_back((finished.id.clone(), finished.call));
        let id = serde_json::from_str(&finished.id).unwrap_or(Value::Null);
        Some(response(&id, &finished.result))
    }
}

/// Serves the agent until it closes its end or stops reading.
pub(crate) async fn run(
    session: Handle,
    mut lines: mpsc::Receiver<String>,
    mut out: impl AsyncWrite + Unpin,
) {
    let (results, mut finished) = mpsc::channel(MOST_RUNNING);
    let mut agent = Agent {
        session,
        running: HashMap::new(),
        done: VecDeque::new(),
        calls: 0,
        results,
    };
    loop {
        let reply = tokio::select! {
            // Cancels are read before answers are written.
            biased;
            line = lines.recv() => match line {
                Some(line) => agent.take(&line).await,
                None => return,
            },
            Some(done) = finished.recv() => agent.finished(&done),
        };
        let Some(reply) = reply else { continue };
        let mut json = reply.to_string();
        json.push('\n');
        let written = async {
            out.write_all(json.as_bytes()).await?;
            out.flush().await
        };
        if let Err(error) = written.await {
            tracing::warn!(%error, "the agent is not reading");
            return;
        }
    }
}
