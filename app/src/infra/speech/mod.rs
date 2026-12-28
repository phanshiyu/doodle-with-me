//! Starts the speech process, talks to it over a socket only this user can reach, and starts it
//! again when it dies.

mod socket;
mod translate;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};

use crate::domain::ports::{Later, Speech, SpeechSink};

/// The most that can wait to be written, and the room kept for what must not be dropped.
const MOST_COMMANDS: usize = 512;
const KEPT_FOR_COMMANDS: usize = 128;
/// How long the process is given to go.
const GOING: Duration = Duration::from_secs(3);

/// Runs the speech program by itself, to look after the model files: `job` is `--list`, `--fetch`,
/// `--check` with what goes with it, or `--remove`. What it says goes to the terminal. Says whether
/// it managed.
///
/// # Errors
///
/// When it cannot be run at all.
pub(crate) fn tend(program: &Path, models: &Path, job: &[&OsStr]) -> std::io::Result<bool> {
    let status = std::process::Command::new(program)
        .args(job)
        .arg("--models")
        .arg(models)
        .stdin(std::process::Stdio::null())
        .status()?;
    Ok(status.success())
}

/// Which speech program to run, and with what.
#[derive(Debug, Clone)]
pub(crate) struct Config {
    pub(crate) program: PathBuf,
    pub(crate) models: PathBuf,
    /// `--ears`, `--words` and `--voice`, as given.
    pub(crate) picks: Vec<OsString>,
}

#[derive(Debug)]
enum Command {
    /// `start` is how many samples came before these.
    Microphone {
        start: u64,
        samples: Vec<i16>,
    },
    Speak {
        sentence: u64,
        text: String,
    },
    Cancel {
        sentence: u64,
    },
    Taken {
        until_ms: u64,
    },
}

/// Shared between the process's two directions.
#[derive(Debug, Default)]
struct Line {
    ready: AtomicBool,
    /// Samples that came before the ones this process was given, which its times leave out.
    base: AtomicU64,
    /// The voice this call started with. A speech process started again is told to use it: a
    /// call never changes voice.
    voice: Mutex<Option<String>>,
}

struct Process {
    commands: mpsc::Sender<Command>,
    line: Arc<Line>,
    offered: u64,
    stop: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}

impl Process {
    fn command(&self, command: Command) {
        if self.commands.try_send(command).is_err() {
            tracing::warn!("speech is not taking commands");
        }
    }
}

impl Speech for Process {
    fn speak(&mut self, sentence: u64, text: &str) {
        self.command(Command::Speak {
            sentence,
            text: text.to_owned(),
        });
    }

    fn cancel(&mut self, sentence: u64) {
        self.command(Command::Cancel { sentence });
    }

    fn taken(&mut self, until_ms: u64) {
        self.command(Command::Taken { until_ms });
    }

    fn microphone(&mut self, samples: Vec<i16>) {
        let start = self.offered;
        self.offered = start.saturating_add(u64::try_from(samples.len()).unwrap_or(0));
        // Sound nobody is ready for, or that there is no room for, is counted and dropped.
        if self.line.ready.load(Ordering::Acquire) && self.commands.capacity() > KEPT_FOR_COMMANDS {
            self.command(Command::Microphone { start, samples });
        }
    }

    fn close(self: Box<Self>) -> Later<'static> {
        Box::pin(async move {
            let Self { stop, mut task, .. } = *self;
            stop.send(()).ok();
            if tokio::time::timeout(GOING, &mut task).await.is_err() {
                task.abort();
            }
        })
    }
}

/// Starts speech and keeps it running until closed. Returns it with the folder of its socket,
/// which is there until then.
///
/// # Errors
///
/// A sentence for the agent, when there is nowhere to put the socket.
pub(crate) fn start(
    config: Config,
    sink: Arc<dyn SpeechSink>,
) -> Result<(Box<dyn Speech>, PathBuf), String> {
    let folder = socket::Folder::make()
        .map_err(|error| format!("cannot make a folder for the speech socket: {error}"))?;
    let path = folder.path().to_path_buf();
    let (commands, inbox) = mpsc::channel(MOST_COMMANDS);
    let (stop, stopping) = oneshot::channel();
    let line = Arc::new(Line::default());
    let task = tokio::spawn(socket::keep_running(
        config,
        folder,
        inbox,
        stopping,
        Arc::clone(&line),
        sink,
    ));
    let process = Process {
        commands,
        line,
        offered: 0,
        stop,
        task,
    };
    Ok((Box::new(process), path))
}

#[cfg(test)]
mod tests;
