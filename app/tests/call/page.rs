//! A page in a few lines: it loads the link, opens the socket, sends a microphone that never stops
//! and plays what it is sent when the test says so.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicI16, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::mcp::{PATIENCE, pause};
use crate::speech::FIRST;

/// What arrived.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Got {
    Message(Value),
    Voice { sentence: u64, samples: usize },
    Closed(u16),
}

pub(crate) struct Response {
    pub(crate) status: u16,
    pub(crate) head: String,
    pub(crate) body: Vec<u8>,
}

pub(crate) struct Page {
    writer: Arc<Mutex<TcpStream>>,
    got: Receiver<Got>,
    seen: Vec<Got>,
    /// The phrase the microphone is hearing, or none.
    saying: Arc<AtomicI16>,
}

fn connect(host: &str) -> Option<TcpStream> {
    let stream = TcpStream::connect(host).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    Some(stream)
}

fn head(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).ok()?;
        head.extend(byte);
    }
    String::from_utf8(head).ok()
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (found, value) = line.split_once(':')?;
        found.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

fn status(head: &str) -> u16 {
    head.split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or(0)
}

/// A plain `GET`.
pub(crate) fn get(host: &str, path: &str, headers: &str) -> Response {
    let read = || {
        let mut stream = connect(host)?;
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{headers}\r\n");
        stream.write_all(request.as_bytes()).ok()?;
        let head = head(&mut stream)?;
        let length = header(&head, "content-length")?.parse().ok()?;
        let mut body = vec![0; length];
        stream.read_exact(&mut body).ok()?;
        Some(Response {
            status: status(&head),
            head,
            body,
        })
    };
    let response = read();
    assert!(response.is_some(), "no answer for {path}");
    response.unwrap_or(Response {
        status: 0,
        head: String::new(),
        body: Vec::new(),
    })
}

/// The host and the path of `http://host/path`.
pub(crate) fn split(link: &str) -> (String, String) {
    let rest = link.strip_prefix("http://").unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or_default();
    (host.to_owned(), format!("/{path}"))
}

/// Follows the link as a browser would, and returns the cookie.
pub(crate) fn open_link(link: &str) -> (String, String) {
    let (host, path) = split(link);
    let first = get(&host, &path, "");
    assert_eq!(first.status, 303, "{}", first.head);
    let cookie = header(&first.head, "set-cookie")
        .and_then(|cookie| cookie.split(';').next())
        .unwrap_or_default()
        .to_owned();
    assert!(first.head.contains("HttpOnly") && first.head.contains("SameSite=Strict"));
    (host, cookie)
}

pub(crate) fn upgrade(host: &str, origin: &str, cookie: &str) -> (Option<TcpStream>, u16) {
    let ask = || {
        let mut stream = connect(host)?;
        let request = format!(
            "GET /call HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\n\
             Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).ok()?;
        let status = status(&head(&mut stream)?);
        Some((stream, status))
    };
    ask().map_or((None, 0), |(stream, status)| {
        ((status == 101).then_some(stream), status)
    })
}

/// A frame from a client, which masks what it sends. A mask of zeros leaves the bytes as they are.
fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x80 | opcode];
    let length = payload.len();
    if let Ok(short @ ..126) = u8::try_from(length) {
        frame.push(0x80 | short);
    } else if let Ok(medium) = u16::try_from(length) {
        frame.push(0x80 | 0x7e);
        frame.extend_from_slice(&medium.to_be_bytes());
    } else {
        frame.push(0x80 | 0x7f);
        frame.extend_from_slice(&u64::try_from(length).unwrap_or(0).to_be_bytes());
    }
    frame.extend_from_slice(&[0; 4]);
    frame.extend_from_slice(payload);
    frame
}

fn read_frame(stream: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut start = [0_u8; 2];
    stream.read_exact(&mut start).ok()?;
    let [first, second] = start;
    let length = match second & 0x7f {
        126 => {
            let mut bytes = [0; 2];
            stream.read_exact(&mut bytes).ok()?;
            u64::from(u16::from_be_bytes(bytes))
        }
        127 => {
            let mut bytes = [0; 8];
            stream.read_exact(&mut bytes).ok()?;
            u64::from_be_bytes(bytes)
        }
        short => u64::from(short),
    };
    let mut payload = vec![0; usize::try_from(length).ok()?];
    stream.read_exact(&mut payload).ok()?;
    Some((first & 0x0f, payload))
}

fn got(opcode: u8, payload: &[u8]) -> Option<Got> {
    match opcode {
        1 => serde_json::from_slice(payload).ok().map(Got::Message),
        2 => {
            let (start, sound) = payload.split_first_chunk::<9>()?;
            let sentence = u64::from_le_bytes(*start.last_chunk::<8>()?);
            Some(Got::Voice {
                sentence,
                samples: sound.len() / 2,
            })
        }
        8 => Some(Got::Closed(u16::from_be_bytes(
            *payload.first_chunk::<2>()?,
        ))),
        _ => None,
    }
}

impl Page {
    /// Opens the socket with a cookie already held.
    pub(crate) fn socket(host: &str, cookie: &str) -> Option<Self> {
        let (stream, status) = upgrade(host, &format!("http://{host}"), cookie);
        assert_eq!(status, 101);
        let mut reader = stream?;
        let writer = reader.try_clone().ok()?;
        reader.set_read_timeout(None).ok()?;
        let writer = Arc::new(Mutex::new(writer));
        let saying = Arc::new(AtomicI16::new(0));
        let (sender, received) = channel();
        std::thread::spawn(move || {
            while let Some((opcode, payload)) = read_frame(&mut reader) {
                if let Some(got) = got(opcode, &payload)
                    && sender.send(got).is_err()
                {
                    return;
                }
            }
        });
        microphone(Arc::clone(&writer), Arc::clone(&saying));
        Some(Self {
            writer,
            got: received,
            seen: Vec::new(),
            saying,
        })
    }

    pub(crate) fn send(&self, message: &Value) {
        let sent = self.writer.lock().is_ok_and(|mut writer| {
            writer
                .write_all(&frame(1, message.to_string().as_bytes()))
                .is_ok()
        });
        assert!(sent, "the socket is gone");
    }

    /// The microphone hears phrase `n` for `ms`, then silence.
    pub(crate) fn say(&self, n: usize, ms: u64) {
        self.start_saying(n);
        pause(ms);
        self.stop_saying();
    }

    pub(crate) fn start_saying(&self, n: usize) {
        let code = i16::try_from(n).map_or(0, |n| FIRST.saturating_add(n));
        self.saying.store(code, Ordering::Release);
    }

    pub(crate) fn stop_saying(&self) {
        self.saying.store(0, Ordering::Release);
    }

    /// Everything that has arrived, waiting until `done` is content with it.
    pub(crate) fn until(&mut self, what: &str, done: impl Fn(&[Got]) -> bool) -> Vec<Got> {
        while !done(&self.seen) {
            match self.got.recv_timeout(PATIENCE) {
                Ok(got) => self.seen.push(got),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    assert!(done(&self.seen), "{what} never came: {:?}", self.seen);
                }
            }
        }
        std::mem::take(&mut self.seen)
    }

    /// Waits for a message of this type and returns it.
    pub(crate) fn message(&mut self, kind: &str) -> Value {
        let mut found = Value::Null;
        let mut before = Vec::new();
        for _ in 0..2_000 {
            while let Some(at) = (!self.seen.is_empty()).then_some(0) {
                match self.seen.remove(at) {
                    Got::Message(message) if message.get("type") == Some(&json!(kind)) => {
                        found = message;
                        break;
                    }
                    other => before.push(other),
                }
            }
            if !found.is_null() {
                break;
            }
            match self.got.recv_timeout(Duration::from_millis(10)) {
                Ok(got) => self.seen.push(got),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(!found.is_null(), "no {kind} came: {before:?}");
        before.append(&mut self.seen);
        self.seen = before;
        found
    }

    /// Whether any message of this type has arrived and not been taken.
    pub(crate) fn has(&mut self, kind: &str) -> bool {
        while let Ok(got) = self.got.try_recv() {
            self.seen.push(got);
        }
        self.seen.iter().any(
            |got| matches!(got, Got::Message(message) if message.get("type") == Some(&json!(kind))),
        )
    }

    pub(crate) fn join(&mut self) {
        self.message("board");
        self.send(&json!({ "type": "join" }));
        while self.message("call").get("state") != Some(&json!("open")) {}
    }
}

/// A microphone: 20 ms of sound every 20 ms, for as long as the socket takes it.
fn microphone(writer: Arc<Mutex<TcpStream>>, saying: Arc<AtomicI16>) {
    std::thread::spawn(move || {
        loop {
            let sample = saying.load(Ordering::Acquire);
            let mut sound = vec![1_u8];
            sound.extend(std::iter::repeat_n(sample.to_le_bytes(), 320).flatten());
            let sent = writer
                .lock()
                .is_ok_and(|mut writer| writer.write_all(&frame(2, &sound)).is_ok());
            if !sent {
                return;
            }
            pause(20);
        }
    });
}
