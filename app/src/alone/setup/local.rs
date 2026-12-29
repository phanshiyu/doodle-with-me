//! The usual way: macOS starts our server when the person logs in, and Claude Code is given its
//! address and a secret.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::claude::Server;
use super::files;

/// What macOS knows it as.
pub(super) const LABEL: &str = "io.github.phanshiyu.doodle-with-me";
/// The port, unless something else has it.
const PORT: u16 = 47_470;
/// How often, and how many times, we look whether it is up.
const LOOK: Duration = Duration::from_millis(100);
const LOOKS: usize = 100;
const ANSWER: Duration = Duration::from_secs(10);

/// Where macOS keeps what it starts at login, and the command that tells it.
#[derive(Debug, Clone)]
pub(super) struct Login {
    pub(super) folder: PathBuf,
    pub(super) launchctl: PathBuf,
    /// The port to take if it is free.
    pub(super) port: u16,
}

impl Login {
    pub(super) fn at(home: &Path) -> Self {
        Self {
            folder: home.join("Library/LaunchAgents"),
            launchctl: PathBuf::from("/bin/launchctl"),
            port: PORT,
        }
    }

    pub(super) fn file(&self) -> PathBuf {
        self.folder.join(format!("{LABEL}.plist"))
    }

    fn tell(&self, arguments: &[&str]) -> bool {
        Command::new(&self.launchctl)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Stops it. It may not have been running.
    pub(super) fn stop(&self) {
        if let Some(user) = user() {
            self.tell(&["bootout", &format!("gui/{user}/{LABEL}")]);
        }
    }

    /// Starts it, and again at every login.
    pub(super) fn start(&self, port: u16) -> Result<(), String> {
        let user = user().ok_or("cannot tell which user this is")?;
        self.stop();
        let file = self.file();
        let file = file.to_str().ok_or("the home folder has an odd name")?;
        // The old one takes a moment to go, and until then macOS refuses the new one.
        let mut told = false;
        for _ in 0..LOOKS {
            told = told || self.tell(&["bootstrap", &format!("gui/{user}"), file]);
            if told && up(port) {
                return Ok(());
            }
            wait();
        }
        Err(if told {
            format!("the local server didn't come up on port {port}")
        } else {
            "macOS wouldn't start the local server. Your company may not allow login items."
                .to_owned()
        })
    }
}

fn wait() {
    // Nothing is ever sent: this only lets the time pass.
    let (_keep, never) = mpsc::channel::<()>();
    never.recv_timeout(LOOK).ok();
}

fn up(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), LOOK).is_ok()
}

fn user() -> Option<String> {
    let output = Command::new("/usr/bin/id").arg("-u").output().ok()?;
    let user = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (!user.is_empty() && user.bytes().all(|byte| byte.is_ascii_digit())).then_some(user)
}

/// The port of last time, or else `wanted` if it is free, or any free one.
pub(super) fn port(before: Option<u16>, wanted: u16) -> Result<u16, String> {
    if let Some(port) = before {
        return Ok(port);
    }
    [wanted, 0]
        .iter()
        .find_map(|port| {
            let free = TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).ok()?;
            Some(free.local_addr().ok()?.port())
        })
        .ok_or_else(|| "no port is free on this computer".to_owned())
}

/// The secret in this file, or a new one. It isn't written yet.
pub(super) fn token(file: &Path) -> Result<String, String> {
    let cannot = |error| format!("cannot use {}: {error}", file.display());
    if let Some(token) = files::read(file).map_err(cannot)? {
        return Ok(token.trim().to_owned());
    }
    let mut bytes = [0_u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut random| random.read_exact(&mut bytes))
        .map_err(|error| format!("no random numbers: {error}"))?;
    Ok(bytes.map(|byte| format!("{byte:02x}")).concat())
}

pub(super) fn server(port: u16, token: &str) -> Server {
    Server {
        url: format!("http://127.0.0.1:{port}/mcp"),
        headers: std::iter::once(("Authorization".to_owned(), format!("Bearer {token}"))).collect(),
        ..Server::default()
    }
}

/// What macOS is told: the program, how to start it, and to keep it going.
pub(super) fn description(
    program: &str,
    port: u16,
    token: &Path,
    models: &Path,
    voice: Option<&str>,
) -> Result<String, String> {
    let name = |path: &Path| {
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("{} is an odd name", path.display()))
    };
    let mut arguments = vec![
        program.to_owned(),
        "serve".to_owned(),
        "--port".to_owned(),
        port.to_string(),
        "--token".to_owned(),
        name(token)?,
        "--models".to_owned(),
        name(models)?,
    ];
    if let Some(voice) = voice {
        arguments.extend(["--voice".to_owned(), voice.to_owned()]);
    }
    let arguments = arguments
        .into_iter()
        .map(|argument| format!("    <string>{}</string>\n", escaped(&argument)))
        .collect::<Vec<_>>()
        .concat();
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{LABEL}</string>\n  \
         <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n  \
         <key>RunAtLoad</key>\n  <true/>\n  <key>KeepAlive</key>\n  <true/>\n  \
         <key>ProcessType</key>\n  <string>Interactive</string>\n</dict>\n</plist>\n"
    ))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Says hello as Claude Code would.
pub(super) fn answers(server: &Server) -> Result<(), String> {
    let place = server
        .url
        .strip_prefix("http://")
        .and_then(|rest| rest.strip_suffix("/mcp"))
        .ok_or("its address is not one of ours")?;
    let address: SocketAddr = place
        .parse()
        .map_err(|_| "its address is not one of ours")?;
    let secret = server
        .headers
        .get("Authorization")
        .map_or("", String::as_str);
    let hello = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}"#;
    let mut stream = TcpStream::connect_timeout(&address, ANSWER)
        .map_err(|_| "the local server isn't running. Run setup again.")?;
    let said = stream
        .set_read_timeout(Some(ANSWER))
        .and_then(|()| {
            write!(
                stream,
                "POST /mcp HTTP/1.1\r\nHost: {place}\r\nAuthorization: {secret}\r\n\
                 Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{hello}",
                hello.len()
            )
        })
        .and_then(|()| {
            let mut answer = String::new();
            stream.take(1 << 20).read_to_string(&mut answer)?;
            Ok(answer)
        })
        .map_err(|error| format!("the local server didn't answer: {error}"))?;
    if said.starts_with("HTTP/1.1 200") && said.contains("\"result\"") {
        Ok(())
    } else {
        Err(format!(
            "the local server said no: {}",
            said.lines().next().unwrap_or("nothing at all")
        ))
    }
}
