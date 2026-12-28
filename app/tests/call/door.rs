//! The tools over HTTP: `doodle-with-me serve`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::mcp::{PATIENCE, Scratch, pause};

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const HELLO: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
const LIST: &str = r#"{"jsonrpc":"2.0","id":"two","method":"tools/list"}"#;

struct Door(Child);

impl Drop for Door {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// Sends one request and returns all that came back.
fn send(port: u16, method: &str, headers: &[(&str, &str)], body: &str) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    let headers = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"));
    let request = format!(
        "{method} /mcp HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n{}\r\n{body}",
        body.len(),
        headers.collect::<Vec<_>>().concat()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    Some(answer)
}

/// How many apps were started for this test's own process.
fn apps() -> usize {
    let mark = format!("--agent {}", std::process::id());
    let listed = Command::new("/bin/ps").args(["-axo", "command="]).output();
    listed.map_or(0, |listed| {
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter(|line| line.ends_with(&mark))
            .count()
    })
}

pub(crate) fn only_an_agent() -> Option<()> {
    let scratch = Scratch::new("door");
    let token = scratch.0.join("token");
    std::fs::write(&token, SECRET).ok()?;
    let port = TcpListener::bind(("127.0.0.1", 0))
        .ok()?
        .local_addr()
        .ok()?
        .port();
    let mut door = Command::new(Path::new(env!("CARGO_BIN_EXE_doodle-with-me")));
    door.args(["serve", "--port", &port.to_string(), "--token"])
        .arg(&token)
        .arg("--models")
        .arg(scratch.0.join("models"))
        .stdin(Stdio::null());
    let door = Door(door.spawn().ok()?);
    for _ in 0..500 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        pause(10);
    }
    let host = format!("127.0.0.1:{port}");
    let secret = format!("Bearer {SECRET}");
    let good = [("Host", host.as_str()), ("Authorization", secret.as_str())];

    // No secret, a wrong one, a web page, and a name somebody pointed at this computer.
    let status = |headers: &[(&str, &str)]| send(port, "POST", headers, HELLO).unwrap_or_default();
    assert!(status(&good[..1]).starts_with("HTTP/1.1 401"));
    assert!(status(&[good[0], ("Authorization", "Bearer 0123")]).starts_with("HTTP/1.1 401"));
    assert!(
        status(&[good[0], good[1], ("Origin", "http://127.0.0.1")]).starts_with("HTTP/1.1 403")
    );
    assert!(status(&[("Host", "evil.example"), good[1]]).starts_with("HTTP/1.1 403"));
    assert_eq!(apps(), 0, "nothing was started for any of them");

    let hello = send(port, "POST", &good, HELLO)?;
    assert!(
        hello.starts_with("HTTP/1.1 200") && hello.contains("\"instructions\""),
        "{hello}"
    );
    let session = hello
        .lines()
        .find_map(|line| line.strip_prefix("mcp-session-id: "))?
        .to_owned();
    assert_eq!(apps(), 1);
    let known = [good[0], good[1], ("Mcp-Session-Id", session.as_str())];
    let list = send(port, "POST", &known, LIST)?;
    assert!(
        list.contains("text/event-stream")
            && list.contains("\"id\":\"two\"")
            && list.contains("\"listen\""),
        "{list}"
    );
    let said = send(
        port,
        "POST",
        &known,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    )?;
    assert!(said.starts_with("HTTP/1.1 202"), "{said}");

    // Its app goes with it, and the agent is told to say hello again.
    assert!(send(port, "DELETE", &known, "")?.starts_with("HTTP/1.1 204"));
    for _ in 0..500 {
        if apps() == 0 {
            break;
        }
        pause(10);
    }
    assert_eq!(apps(), 0);
    assert!(send(port, "POST", &known, LIST)?.starts_with("HTTP/1.1 404"));
    drop(door);
    Some(())
}
