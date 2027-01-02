//! The socket, the child process and its restarts.

use std::ffi::OsString;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use doodle_speech_protocol::{Frame, MAX_PAYLOAD, ToApp, ToSpeech, read_frame};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixListener;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::process::{Child, Command as Program};
use tokio::sync::{mpsc, oneshot};

use crate::domain::ports::{SpeechEvent, SpeechLost, SpeechSink};

use super::{Command, Config, Line, translate};

/// The longest socket path macOS takes, with room to spare.
const MOST_PATH: usize = 100;
/// How long the process has to connect. It does so before it loads anything.
const CONNECT: Duration = Duration::from_secs(20);
/// How long one write may wait.
const WRITE: Duration = Duration::from_secs(2);
/// Deaths within this long, this many, and it is given up on.
const DEATHS: usize = 3;
const WITHIN: Duration = Duration::from_secs(60);

/// A folder only this user can open, taken away when dropped.
#[derive(Debug)]
pub(super) struct Folder(PathBuf);

impl Folder {
    pub(super) fn make() -> io::Result<Self> {
        let pid = std::process::id();
        for n in 0..100_u32 {
            let name = format!("dwm-{pid}-{n}");
            let mut path = std::env::temp_dir().join(&name);
            if path.as_os_str().len().saturating_add(2) > MOST_PATH {
                path = Path::new("/tmp").join(&name);
            }
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!(%error, "the speech socket's folder was not removed");
        }
    }
}

/// Why one run of the process ended.
enum Over {
    /// We were told to stop.
    Stopped,
    /// It says something no restart would mend.
    Lost(SpeechLost),
    Died,
}

pub(super) async fn keep_running(
    config: Config,
    folder: Folder,
    mut commands: mpsc::Receiver<Command>,
    mut stopping: oneshot::Receiver<()>,
    line: Arc<Line>,
    sink: Arc<dyn SpeechSink>,
) {
    let socket = folder.path().join("s");
    let mut deaths: Vec<Instant> = Vec::new();
    let lost = loop {
        line.ready.store(false, Ordering::Release);
        match run(&config, &socket, &mut commands, &mut stopping, &line, &sink).await {
            Over::Stopped => return,
            Over::Lost(lost) => break lost,
            Over::Died => {}
        }
        let now = Instant::now();
        deaths.retain(|at| now.duration_since(*at) < WITHIN);
        deaths.push(now);
        if deaths.len() >= DEATHS {
            break SpeechLost::Crashes;
        }
        tracing::warn!("speech died; starting it again");
        sink.speech(SpeechEvent::Restarted).await;
    };
    line.ready.store(false, Ordering::Release);
    sink.speech(SpeechEvent::Lost(lost)).await;
    // The folder stays until the call ends.
    stopping.await.ok();
}

/// The child, and what it takes to hear it.
struct Started {
    child: Child,
    listener: UnixListener,
}

/// `--voice` with the voice the call has, unless one was picked for us anyway.
pub(super) fn kept_voice(picks: &[OsString], line: &Line) -> Vec<OsString> {
    let kept = line.voice.lock().ok().and_then(|voice| voice.clone());
    match kept {
        Some(voice) if !picks.iter().any(|pick| pick == "--voice") => {
            vec!["--voice".into(), voice.into()]
        }
        _ => Vec::new(),
    }
}

fn spawn(config: &Config, socket: &Path, line: &Line) -> io::Result<Started> {
    match std::fs::remove_file(socket) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let listener = UnixListener::bind(socket)?;
    let child = Program::new(&config.program)
        .arg(socket)
        .arg("--models")
        .arg(&config.models)
        .args(&config.picks)
        .args(kept_voice(&config.picks, line))
        .stdin(Stdio::null())
        // Our stdout is for the agent, and the speech libraries like to print.
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()?;
    Ok(Started { child, listener })
}

/// Kills the child and waits for it, so it is gone when this returns.
async fn reap(mut child: Child) {
    if let Err(error) = child.kill().await {
        tracing::warn!(%error, "speech could not be killed");
    }
}

async fn run(
    config: &Config,
    socket: &Path,
    commands: &mut mpsc::Receiver<Command>,
    stopping: &mut oneshot::Receiver<()>,
    line: &Arc<Line>,
    sink: &Arc<dyn SpeechSink>,
) -> Over {
    let Started {
        mut child,
        listener,
    } = match spawn(config, socket, line) {
        Ok(started) => started,
        Err(error) => {
            tracing::error!(%error, "speech could not be started");
            return Over::Lost(SpeechLost::Start);
        }
    };
    let accepted = tokio::select! {
        accepted = tokio::time::timeout(CONNECT, listener.accept()) => accepted,
        _ = child.wait() => return Over::Died,
        _ = &mut *stopping => {
            reap(child).await;
            return Over::Stopped;
        }
    };
    let Ok(Ok((stream, _))) = accepted else {
        reap(child).await;
        return Over::Died;
    };
    let (from_speech, mut to_speech) = stream.into_split();
    let mut reading = tokio::spawn(read(from_speech, Arc::clone(line), Arc::clone(sink)));
    let mut sent = 0_u64;
    let over = loop {
        tokio::select! {
            _ = &mut *stopping => break Over::Stopped,
            read = &mut reading => break match read {
                Ok(Some(lost)) => Over::Lost(lost),
                _ => Over::Died,
            },
            _ = child.wait() => break Over::Died,
            command = commands.recv() => {
                let Some(command) = command else { break Over::Stopped };
                if write(&mut to_speech, command, line, &mut sent).await.is_err() {
                    break Over::Died;
                }
            }
        }
    };
    // What it said before it died may explain why.
    let over = if matches!(over, Over::Died) && !reading.is_finished() {
        match tokio::time::timeout(Duration::from_millis(200), &mut reading).await {
            Ok(Ok(Some(lost))) => Over::Lost(lost),
            _ => Over::Died,
        }
    } else {
        over
    };
    reading.abort();
    reap(child).await;
    over
}

async fn write(
    to_speech: &mut OwnedWriteHalf,
    command: Command,
    line: &Line,
    sent: &mut u64,
) -> io::Result<()> {
    let base_ms = line.base.load(Ordering::Acquire) / 16;
    let frame = match command {
        Command::Microphone { start, samples } => {
            line.base
                .store(start.saturating_sub(*sent), Ordering::Release);
            *sent = sent.saturating_add(u64::try_from(samples.len()).unwrap_or(0));
            Some(Frame::Microphone(samples))
        }
        Command::Speak { sentence, text } => ToSpeech::Speak { sentence, text }.frame().ok(),
        Command::Cancel { sentence } => ToSpeech::Cancel { sentence }.frame().ok(),
        Command::Taken { until_ms } => ToSpeech::Taken {
            until_ms: until_ms.saturating_sub(base_ms),
        }
        .frame()
        .ok(),
    };
    let Some(Ok(bytes)) = frame.map(|frame| frame.encode()) else {
        tracing::warn!("a command could not be written");
        return Ok(());
    };
    tokio::time::timeout(WRITE, to_speech.write_all(&bytes))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

/// The next frame, or nothing when the connection ends or says something impossible.
async fn next(from_speech: &mut OwnedReadHalf) -> Option<Frame> {
    let mut frame = vec![0_u8; 5];
    from_speech.read_exact(&mut frame).await.ok()?;
    let length = frame
        .last_chunk::<4>()
        .and_then(|length| usize::try_from(u32::from_le_bytes(*length)).ok())?;
    if length > MAX_PAYLOAD {
        return None;
    }
    frame.resize(length.saturating_add(5), 0);
    from_speech.read_exact(frame.get_mut(5..)?).await.ok()?;
    read_frame(&mut frame.as_slice()).ok().flatten()
}

/// Passes on what speech says until the connection ends. Returns why, if it said it is no use.
async fn read(
    mut from_speech: OwnedReadHalf,
    line: Arc<Line>,
    sink: Arc<dyn SpeechSink>,
) -> Option<SpeechLost> {
    while let Some(frame) = next(&mut from_speech).await {
        let event = match frame {
            Frame::Voice { sentence, samples } => Some(SpeechEvent::Sound { sentence, samples }),
            Frame::Message(json) => match ToApp::parse(&json) {
                Ok(ToApp::Failed { what, .. }) if what == "models" => {
                    tracing::error!("speech could not load its models");
                    return Some(SpeechLost::Models);
                }
                Ok(message) => {
                    if let ToApp::Ready { voice, .. } = &message {
                        if let Ok(mut kept) = line.voice.lock() {
                            kept.get_or_insert_with(|| voice.clone());
                        }
                        line.ready.store(true, Ordering::Release);
                    }
                    translate::event(message, line.base.load(Ordering::Acquire) / 16)
                }
                Err(_) => {
                    // Not what it said: that may be words.
                    tracing::warn!(bytes = json.len(), "speech said something unknown");
                    None
                }
            },
            // Sound from the microphone only goes the other way.
            Frame::Microphone(_) => None,
        };
        if let Some(event) = event {
            sink.speech(event).await;
        }
    }
    None
}
