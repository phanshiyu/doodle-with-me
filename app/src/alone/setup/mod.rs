//! `doodle-with-me setup`, `check`, `remove` and `calls`: what the person runs themselves, in a
//! terminal, to put doodle-with-me into Claude Code, try it, take it out, and tidy saved calls.
//!
//! Setup shows everything it will add and asks first. It only ever touches its own entries.

mod calls;
mod check;
mod claude;
mod files;
mod install;
mod json;
mod local;
mod settings;
#[cfg(test)]
mod tests;

use std::io::{BufRead, Write};
use std::path::PathBuf;

use crate::domain::home::{logs, support};

use claude::Claude;
use local::Login;

/// How Claude Code reaches us.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// It is given the address of a small server that starts at login.
    Http,
    /// It starts the program itself.
    Stdio,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    Setup {
        /// The way asked for. Without one, the last choice stands, and `Http` is the first.
        way: Option<Way>,
        /// The voice asked for: kept across updates. `auto` forgets an earlier choice.
        voice: Option<&'static str>,
    },
    Check,
    Remove,
    Calls,
}

/// The person at the terminal.
struct Talk<'a> {
    input: &'a mut dyn BufRead,
    out: &'a mut dyn Write,
}

impl Talk<'_> {
    fn say(&mut self, line: &str) {
        // A terminal that has gone away is not a reason to stop half way.
        writeln!(self.out, "{line}").ok();
    }

    /// The answer to a question. No answer at all is the end of the input.
    fn ask(&mut self, question: &str) -> Option<String> {
        write!(self.out, "{question} ").ok();
        self.out.flush().ok();
        let mut line = String::new();
        let read = self.input.read_line(&mut line).ok()?;
        (read > 0).then(|| line.trim().to_owned())
    }

    /// Only a yes is a yes.
    fn yes(&mut self, question: &str) -> bool {
        let answer = self.ask(&format!("{question} [y/N]"));
        answer
            .is_some_and(|line| line.eq_ignore_ascii_case("y") || line.eq_ignore_ascii_case("yes"))
    }
}

/// Where everything is on this computer.
#[derive(Debug, Clone)]
struct Machine {
    /// Our own folder.
    support: PathBuf,
    /// The folder of the log the server and the app keep.
    logs: PathBuf,
    claude: Claude,
    login: Login,
    /// This program.
    program: PathBuf,
    /// The project the person is in.
    project: PathBuf,
}

impl Machine {
    fn models(&self) -> PathBuf {
        self.support.join("models")
    }

    fn bin(&self) -> PathBuf {
        self.support.join("bin")
    }

    fn record(&self) -> PathBuf {
        self.support.join("install.json")
    }

    /// The local server's secret.
    fn token(&self) -> PathBuf {
        self.support.join("token")
    }

    fn backups(&self) -> PathBuf {
        self.support.join("backups")
    }

    /// The speech program is always beside this one.
    fn speech(&self) -> PathBuf {
        self.program.with_file_name("doodle-speech")
    }
}

/// Claude Code says where its settings are only through the environment.
#[expect(
    clippy::disallowed_methods,
    reason = "CLAUDE_CONFIG_DIR is how Claude Code itself is told where its settings are"
)]
fn config_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn machine() -> Result<Machine, String> {
    let home = std::env::home_dir()
        .filter(|home| home.is_absolute())
        .ok_or("there is no home folder to look in")?;
    let program =
        std::env::current_exe().map_err(|error| format!("cannot find this program: {error}"))?;
    let project = std::env::current_dir()
        .map_err(|error| format!("cannot tell which folder this is: {error}"))?;
    Ok(Machine {
        support: support(&home),
        logs: logs(&home),
        claude: Claude::at(&home, config_dir()),
        login: Login::at(&home),
        program,
        project,
    })
}

/// Runs one of the commands at the terminal. Says whether all went well.
pub(crate) fn run(command: &Command) -> bool {
    // Unlocked: the programs setup runs write to the same terminal.
    let mut input = std::io::BufReader::new(std::io::stdin());
    let mut out = std::io::stdout();
    let mut talk = Talk {
        input: &mut input,
        out: &mut out,
    };
    let done = machine().and_then(|machine| match command {
        Command::Setup { way, voice } => install::setup(&machine, &mut talk, *way, *voice),
        Command::Check => Ok(check::run(&machine, &mut talk)),
        Command::Remove => install::remove(&machine, &mut talk),
        Command::Calls => calls::run(&machine.project, &mut talk).map(|()| true),
    });
    done.unwrap_or_else(|why| {
        talk.say(&why);
        false
    })
}
