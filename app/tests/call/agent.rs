//! A fake agent: a process of its own that starts the app, passes its messages along, and runs
//! the hook from itself, as an agent does.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::json;

/// What the test sends to have the hook run: the word and the session id the hook is told.
pub(crate) const HOOK: &str = "hook ";

/// Runs the hook the way an agent does, and returns what it printed.
pub(crate) fn hook(mut command: Command, input: &str) -> String {
    let child = command
        .arg("hook")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return "the hook would not start".to_owned();
    };
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).ok();
    }
    child.wait_with_output().map_or_else(
        |error| error.to_string(),
        |output| {
            assert!(output.status.success(), "the hook failed");
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        },
    )
}

pub(crate) fn input(session: &str) -> String {
    json!({
        "session_id": session,
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": "true" },
    })
    .to_string()
}

/// `agent <app> <app's arguments>`: the environment is handed on as it is.
pub(crate) fn run(arguments: &[String]) {
    let Some((app, rest)) = arguments.split_first() else {
        return;
    };
    let child = Command::new(app).args(rest).stdin(Stdio::piped()).spawn();
    let Ok(mut child) = child else { return };
    let Some(mut to_app) = child.stdin.take() else {
        return;
    };
    for line in BufReader::new(std::io::stdin())
        .lines()
        .map_while(Result::ok)
    {
        if let Some(session) = line.strip_prefix(HOOK) {
            let printed = hook(Command::new(app), &input(session));
            let mut out = std::io::stdout().lock();
            if writeln!(out, "{HOOK}{printed}").is_err() {
                break;
            }
        } else if writeln!(to_app, "{line}").is_err() {
            break;
        }
    }
    drop(to_app);
    child.wait().ok();
}
