//! `doodle-with-me`: the MCP server a coding agent starts to talk with its person over a shared
//! whiteboard. `doodle-with-me hook` is what the agent runs before each tool call, and `setup`,
//! `check`, `remove` and `calls` are what the person runs.
//!
//! Only MCP messages go to stdout. The log goes to stderr and to a small file, and never holds what
//! anyone said or drew.

mod edge {
    pub(crate) mod agent;
    pub(crate) mod cut_in;
    pub(crate) mod page;
}
mod alone {
    pub(crate) mod bridge;
    pub(crate) mod hook;
    pub(crate) mod setup;
}
mod app {
    pub(crate) mod layout;
    pub(crate) mod pen;
    pub(crate) mod session;
    pub(crate) mod turns;
}
mod scene;
mod infra {
    pub(crate) mod elk;
    pub(crate) mod files;
    pub(crate) mod speech;
}
mod domain;

use std::ffi::OsString;
use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, TryLockError};
use std::time::Duration;

use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

use crate::alone::{bridge, hook, setup};
use crate::app::session::{self, Call, Handle, Outside};
use crate::domain::arrange::Arranger;
use crate::domain::hook::Greeting;
use crate::domain::ports::{Later, Running};
use crate::edge::{agent, cut_in, page};
use crate::infra::{elk, files, speech};

/// The longest line the agent may send.
const MOST_LINE: u64 = 1 << 20;

#[derive(Debug, thiserror::Error)]
#[error(
    "usage: doodle-with-me [--models PATH] [--speech PATH] [--ears NAME] [--words NAME] \
     [--voice NAME] [--browser PROGRAM | --no-browser] [--port NUMBER], \
     or doodle-with-me setup [--http | --stdio] [--voice chatterbox|kokoro|auto] | check | remove | calls | hook, \
     or doodle-with-me serve --port NUMBER --token FILE [what each app is started with]"
)]
struct Usage;

#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    models: Option<PathBuf>,
    speech: Option<PathBuf>,
    /// The model choices, passed on to speech.
    picks: Vec<OsString>,
    browser: Option<OsString>,
    /// The person opens the link themselves, for example from another computer through a tunnel.
    no_browser: bool,
    /// A fixed port for the page. The computer picks one otherwise.
    port: u16,
    /// The agent's process, when somebody else started us for it.
    agent: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Hook,
    Bridge(bridge::Options),
    Tend(setup::Command),
    Serve(Options),
}

fn arguments(mut given: impl Iterator<Item = OsString>) -> Option<Mode> {
    let mut options = Options::default();
    let mut first = true;
    while let Some(argument) = given.next() {
        match argument.to_str()? {
            "hook" if first => return given.next().is_none().then_some(Mode::Hook),
            "serve" if first => return serving(given).map(Mode::Bridge),
            "setup" if first => return setting_up(given),
            "check" if first => return alone(given, setup::Command::Check),
            "remove" if first => return alone(given, setup::Command::Remove),
            "calls" if first => return alone(given, setup::Command::Calls),
            "--models" => options.models = Some(given.next()?.into()),
            "--speech" => options.speech = Some(given.next()?.into()),
            "--browser" => options.browser = Some(given.next()?),
            "--no-browser" => options.no_browser = true,
            "--port" => options.port = given.next()?.to_str()?.parse().ok()?,
            "--agent" => options.agent = Some(given.next()?.to_str()?.parse().ok()?),
            "--ears" | "--words" | "--voice" => {
                options.picks.push(argument);
                options.picks.push(given.next()?);
            }
            _ => return None,
        }
        first = false;
    }
    Some(Mode::Serve(options))
}

/// `setup`, with `--http` or `--stdio` and `--voice`, in either order.
fn setting_up(mut given: impl Iterator<Item = OsString>) -> Option<Mode> {
    let (mut way, mut voice) = (None, None);
    while let Some(argument) = given.next() {
        match argument.to_str()? {
            "--http" if way.is_none() => way = Some(setup::Way::Http),
            "--stdio" if way.is_none() => way = Some(setup::Way::Stdio),
            "--voice" if voice.is_none() => {
                voice = Some(match given.next()?.to_str()? {
                    "chatterbox" => "chatterbox",
                    "kokoro" => "kokoro-heart",
                    "auto" => "auto",
                    _ => return None,
                });
            }
            _ => return None,
        }
    }
    Some(Mode::Tend(setup::Command::Setup { way, voice }))
}

/// The port, the file with the secret, and the rest for each app.
fn serving(mut given: impl Iterator<Item = OsString>) -> Option<bridge::Options> {
    let port = (given.next()? == "--port").then(|| given.next())??;
    let token = (given.next()? == "--token").then(|| given.next())??;
    let app: Vec<OsString> = given.collect();
    // Refused here, not each time an agent comes.
    matches!(arguments(app.iter().cloned()), Some(Mode::Serve(_))).then_some(())?;
    Some(bridge::Options {
        port: port.to_str()?.parse().ok()?,
        token: token.into(),
        app,
    })
}

/// A command that takes nothing more.
fn alone(mut given: impl Iterator<Item = OsString>, command: setup::Command) -> Option<Mode> {
    given.next().is_none().then_some(Mode::Tend(command))
}

/// What a panic would leave behind: nothing runs after it, so it is taken away from its hook.
static LEFTOVERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn remember(path: PathBuf) {
    if let Ok(mut leftovers) = LEFTOVERS.lock() {
        leftovers.push(path);
    }
}

fn clear_up() {
    let mut leftovers = match LEFTOVERS.try_lock() {
        Ok(leftovers) => leftovers,
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    for path in leftovers.drain(..) {
        let removed = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if removed.is_err() {
            // It was already taken away.
            tracing::debug!("nothing to remove");
        }
    }
}

/// The hook's door when it could not be made: the call goes on, and `listen` hands the words over.
struct NoDoor;

impl Running for NoDoor {
    fn close(self: Box<Self>) -> Later<'static> {
        Box::pin(std::future::ready(()))
    }
}

/// The real speech process, page, hook's door and files.
struct World {
    options: Options,
    session_id: Option<String>,
}

impl Outside for World {
    fn arranger(&self) -> Option<Arc<dyn Arranger>> {
        Some(Arc::new(elk::Elk::default()))
    }

    fn open(&mut self, session: Handle) -> Result<Call, String> {
        let Some(models) = self.options.models.clone() else {
            return Err(
                "there is no models folder; start doodle-with-me with --models PATH".into(),
            );
        };
        let program = match &self.options.speech {
            Some(path) => path.clone(),
            None => std::env::current_exe()
                .map_err(|error| format!("cannot find doodle-speech: {error}"))?
                .with_file_name("doodle-speech"),
        };
        if !program.is_file() {
            return Err("doodle-speech is not there; build it or pass --speech PATH".into());
        }
        let config = speech::Config {
            program,
            models,
            picks: self.options.picks.clone(),
        };
        let (talker, folder) = speech::start(config, Arc::new(session.clone()))?;
        remember(folder);
        let browser = self
            .options
            .browser
            .clone()
            .unwrap_or_else(|| "open".into());
        let browser = (!self.options.no_browser).then_some(&browser);
        let (page, link) = page::open(session.clone(), self.options.port, browser)?;
        let greeting = Greeting {
            session: self.session_id.clone(),
            agent: self
                .options
                .agent
                .unwrap_or_else(std::os::unix::process::parent_id),
        };
        let hooks: Box<dyn Running> = match cut_in::listen(session, greeting) {
            Ok((door, socket)) => {
                remember(socket);
                door
            }
            Err(error) => {
                tracing::warn!(%error, "the hook will not be able to reach this call");
                Box::new(NoDoor)
            }
        };
        let project = std::env::current_dir()
            .map_err(|error| format!("cannot tell which project this is: {error}"))?;
        Ok(Call {
            speech: talker,
            journal: files::open(&project),
            page,
            hooks,
            link,
            opened: !self.options.no_browser,
        })
    }
}

/// The agent's lines, read on a thread of their own so that nothing waits on stdin at the end.
fn lines() -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel(64);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            let mut line = String::new();
            let read = (&mut input).take(MOST_LINE).read_line(&mut line);
            // The end, or a line too long to make sense of.
            let whole = matches!(read, Ok(length) if length > 0) && line.ends_with('\n');
            if !whole || sender.blocking_send(line).is_err() {
                return;
            }
        }
    });
    receiver
}

async fn serve_http(options: bridge::Options) -> std::io::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    // The apps end by themselves once their input does.
    tokio::select! {
        served = bridge::run(options) => served,
        _ = terminate.recv() => Ok(()),
        _ = interrupt.recv() => Ok(()),
    }
}

async fn serve(world: World) -> std::io::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hang_up = signal(SignalKind::hangup())?;
    let (session, running) = session::run(world);
    tokio::select! {
        () = agent::run(session.clone(), lines(), tokio::io::stdout()) => {}
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
        _ = hang_up.recv() => {}
    }
    session.shutdown().await;
    running.await.map_err(std::io::Error::other)
}

/// The agent says which session it is only through the environment.
#[expect(
    clippy::disallowed_methods,
    reason = "Claude Code gives a server its session id no other way; it only tells calls apart"
)]
fn session_id() -> Option<String> {
    std::env::var("CLAUDE_CODE_SESSION_ID").ok()
}

/// A line of the log goes to stderr and to the log file. The file may be missing, and neither
/// failing is a reason to stop.
struct Tee {
    file: Option<files::LogWriter>,
}

impl Write for Tee {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if let Some(file) = &mut self.file {
            file.write_all(bytes).ok();
        }
        std::io::stderr().write_all(bytes).ok();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn main() -> ExitCode {
    let mode = arguments(std::env::args_os().skip(1));
    if mode == Some(Mode::Hook) {
        // Quick and quiet: it runs before every tool call.
        hook::run();
        return ExitCode::SUCCESS;
    }
    if let Some(Mode::Tend(command)) = &mode {
        // These talk to a person, so there is no log in between.
        return if setup::run(command) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    // The server that starts at login has nowhere for stderr to go, so the log is a file too.
    let log = std::env::home_dir()
        .filter(|home| home.is_absolute())
        .and_then(|home| files::Log::open(&domain::home::logs(&home)).ok());
    tracing_subscriber::fmt()
        .with_writer(move || Tee {
            file: log.as_ref().map(files::Log::writer),
        })
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .init();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");
    let options = match mode {
        Some(Mode::Bridge(options)) => return ended(run(serve_http(options))),
        Some(Mode::Serve(options)) => options,
        _ => {
            tracing::error!(error = %Usage, "stopping");
            return ExitCode::FAILURE;
        }
    };
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        clear_up();
        print(panic);
    }));
    let world = World {
        options,
        session_id: session_id(),
    };
    ended(run(serve(world)))
}

fn run(work: impl Future<Output = std::io::Result<()>>) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let done = runtime.block_on(work);
    // The thread reading stdin may still be waiting.
    runtime.shutdown_timeout(Duration::from_millis(200));
    done
}

fn ended(served: std::io::Result<()>) -> ExitCode {
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "stopping");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(given: &[&str]) -> Option<Mode> {
        arguments(given.iter().map(OsString::from))
    }

    #[test]
    fn the_hook_stands_alone() {
        assert_eq!(parse(&["hook"]), Some(Mode::Hook));
        assert_eq!(parse(&["hook", "now"]), None);
        assert_eq!(parse(&["--models", "m", "hook"]), None);
    }

    #[test]
    fn the_commands_for_a_person_stand_alone_too() {
        assert_eq!(parse(&["check"]), Some(Mode::Tend(setup::Command::Check)));
        assert_eq!(parse(&["remove", "--all"]), None);
        assert_eq!(
            parse(&["setup"]),
            Some(Mode::Tend(setup::Command::Setup {
                way: None,
                voice: None,
            }))
        );
        for (flag, way) in [("--http", setup::Way::Http), ("--stdio", setup::Way::Stdio)] {
            assert_eq!(
                parse(&["setup", flag]),
                Some(Mode::Tend(setup::Command::Setup {
                    way: Some(way),
                    voice: None,
                }))
            );
        }
        assert_eq!(parse(&["setup", "--http", "--stdio"]), None);
        assert_eq!(parse(&["setup", "--stdio", "--http"]), None);
        assert_eq!(parse(&["setup", "--http", "--http"]), None);
        assert_eq!(parse(&["setup", "--shout"]), None);
        assert_eq!(
            parse(&["setup", "--voice", "kokoro", "--http"]),
            Some(Mode::Tend(setup::Command::Setup {
                way: Some(setup::Way::Http),
                voice: Some("kokoro-heart"),
            }))
        );
        assert_eq!(parse(&["setup", "--voice", "mine"]), None);
        assert_eq!(parse(&["setup", "--voice"]), None);
        assert_eq!(parse(&["--port", "1", "setup"]), None);
    }

    #[test]
    fn the_door_needs_a_port_a_secret_and_good_options_for_its_apps() {
        let good = parse(&["serve", "--port", "7", "--token", "t", "--models", "m"]);
        let options = bridge::Options {
            port: 7,
            token: "t".into(),
            app: vec!["--models".into(), "m".into()],
        };
        assert_eq!(good, Some(Mode::Bridge(options)));
        assert_eq!(parse(&["serve", "--port", "7"]), None);
        assert_eq!(
            parse(&["serve", "--port", "7", "--token", "t", "hook"]),
            None
        );
        assert_eq!(
            parse(&["serve", "--port", "7", "--token", "t", "--odd"]),
            None
        );
    }

    #[test]
    fn the_model_choices_are_passed_on_as_given() {
        let parsed = parse(&["--models", "m", "--voice", "v", "--speech", "s"]);
        let Some(Mode::Serve(options)) = parsed else {
            assert!(parsed.is_some());
            return;
        };
        assert_eq!(options.picks, ["--voice", "v"]);
        assert_eq!(options.models, Some("m".into()));
        assert_eq!(parse(&["--port", "4747", "--no-browser"]), {
            let options = Options {
                port: 4_747,
                no_browser: true,
                ..Options::default()
            };
            Some(Mode::Serve(options))
        });
        assert_eq!(parse(&["--port", "70000"]), None);
        assert_eq!(parse(&["--models"]), None);
        assert_eq!(parse(&["--shout"]), None);
    }

    #[test]
    fn what_a_panic_would_leave_is_taken_away() {
        let folder = std::env::temp_dir().join(format!("dwm-leftover-{}", std::process::id()));
        assert!(std::fs::create_dir_all(folder.join("inside")).is_ok());
        remember(folder.clone());
        clear_up();
        assert!(!folder.exists());
    }
}
