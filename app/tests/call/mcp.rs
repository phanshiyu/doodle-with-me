//! The agent's side of the pipe.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

/// The longest anything in a test is waited for.
pub(crate) const PATIENCE: Duration = Duration::from_secs(20);

pub(crate) fn note(out: &mut std::io::Stdout, line: &str) {
    assert!(writeln!(out, "{line}").is_ok());
}

/// Waits without a sleep, which the lints rule out.
pub(crate) fn pause(ms: u64) {
    std::thread::park_timeout(Duration::from_millis(ms));
}

/// A folder of the test's own, short enough for a socket, taken away afterwards.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new(name: &str) -> Self {
        let path = PathBuf::from(format!("/tmp/dwmt-{name}-{}", std::process::id()));
        assert!(std::fs::create_dir_all(path.join("tmp")).is_ok());
        assert!(std::fs::create_dir_all(path.join("project")).is_ok());
        assert!(std::fs::create_dir_all(path.join("models")).is_ok());
        // Stands in for the browser: it writes down the link.
        let browser = path.join("browser");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n",
            path.join("links").display()
        );
        assert!(std::fs::write(&browser, script).is_ok());
        let made = Command::new("/bin/chmod").arg("+x").arg(&browser).status();
        assert!(made.is_ok_and(|status| status.success()));
        Self(path)
    }

    /// How the app is started in this folder.
    pub(crate) fn app(&self, program: &Path, session: &str) -> Command {
        let mut command = Command::new(program);
        let speech = std::env::current_exe().unwrap_or_default();
        command
            .arg("--speech")
            .arg(speech)
            .arg("--models")
            .arg(self.0.join("models"))
            .arg("--browser")
            .arg(self.0.join("browser"))
            .current_dir(self.0.join("project"))
            .env("TMPDIR", self.0.join("tmp"))
            .env("CLAUDE_CODE_SESSION_ID", session);
        command
    }

    /// The `n`th link the browser was given.
    pub(crate) fn link(&self, n: usize) -> String {
        for _ in 0..1_000 {
            let links = std::fs::read_to_string(self.0.join("links")).unwrap_or_default();
            if let Some(link) = links.lines().nth(n)
                && links.ends_with('\n')
            {
                return link.to_owned();
            }
            pause(10);
        }
        assert!(n == usize::MAX, "no link came");
        String::new()
    }

    /// The names of what is left in the temporary folder.
    pub(crate) fn leftovers(&self) -> Vec<String> {
        std::fs::read_dir(self.0.join("tmp"))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// An app, or a fake agent in front of one, spoken to over its stdin and stdout.
pub(crate) struct Mcp {
    pub(crate) child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    answered: HashMap<u64, Value>,
    calls: u64,
}

impl Mcp {
    pub(crate) fn start(mut command: Command) -> Option<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .ok()?;
        let input = child.stdin.take();
        let output = child.stdout.take();
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            let Some(output) = output else { return };
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Some(Self {
            child,
            input,
            lines,
            answered: HashMap::new(),
            calls: 0,
        })
    }

    pub(crate) fn write(&mut self, line: &str) {
        let written = self.input.as_mut().is_some_and(|input| {
            writeln!(input, "{line}")
                .and_then(|()| input.flush())
                .is_ok()
        });
        assert!(written, "the app is gone");
    }

    /// Sends a request and returns its id.
    pub(crate) fn request(&mut self, method: &str, params: &Value) -> u64 {
        self.calls = self.calls.saturating_add(1);
        let id = self.calls;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.write(&message.to_string());
        id
    }

    pub(crate) fn tool(&mut self, name: &str, arguments: &Value) -> u64 {
        self.request(
            "tools/call",
            &json!({ "name": name, "arguments": arguments }),
        )
    }

    /// A line that is not a response.
    pub(crate) fn line(&self) -> String {
        self.lines.recv_timeout(PATIENCE).unwrap_or_default()
    }

    pub(crate) fn response(&mut self, id: u64) -> Value {
        loop {
            if let Some(found) = self.answered.remove(&id) {
                return found;
            }
            let line = self.line();
            assert!(!line.is_empty(), "no answer to request {id}");
            let message: Value = serde_json::from_str(&line).unwrap_or_default();
            let n = message.get("id").and_then(Value::as_u64).unwrap_or(0);
            self.answered.insert(n, message);
        }
    }

    /// The JSON a tool answered with, with the map that follows it put back in under its name.
    pub(crate) fn result(&mut self, id: u64) -> Value {
        answered(&self.response(id))
    }

    pub(crate) fn hello(&mut self) {
        let id = self.request("initialize", &json!({ "protocolVersion": "2025-06-18" }));
        let response = self.response(id);
        assert_eq!(
            response.pointer("/result/protocolVersion"),
            Some(&json!("2025-06-18"))
        );
        self.write(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        let id = self.request("tools/list", &json!({}));
        let response = self.response(id);
        let names: Vec<&str> = response
            .pointer("/result/tools")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|tool| tool.get("name")?.as_str())
            .collect();
        assert_eq!(names, ["start", "listen", "say", "plan", "look", "end"]);
    }

    /// Closes stdin and waits for the program to end.
    pub(crate) fn finish(mut self) {
        self.input = None;
        for _ in 0..1_000 {
            if let Ok(Some(status)) = self.child.try_wait() {
                assert!(status.success(), "{status}");
                return;
            }
            pause(10);
        }
        assert!(self.child.kill().is_ok());
        assert_eq!(self.calls, u64::MAX, "it did not end when stdin closed");
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.child.kill().ok();
            self.child.wait().ok();
        }
    }
}

/// The JSON of a tool's answer. A second text headed `map:` or `board_now:` is added under that
/// name.
pub(crate) fn answered(response: &Value) -> Value {
    let text = |at: usize| {
        response
            .pointer(&format!("/result/content/{at}/text"))
            .and_then(Value::as_str)
            .unwrap_or_default()
    };
    let first = text(0);
    let mut value = serde_json::from_str(first).unwrap_or_else(|_| json!({ "error": first }));
    if let (Some(value), Some((heading, map))) = (value.as_object_mut(), text(1).split_once(":\n"))
        && ["map", "board_now"].contains(&heading)
    {
        value.insert(heading.to_owned(), json!(map));
    }
    value
}
