//! Has a new diagram set out by ELK, a layout program written in JavaScript, in the runner that
//! comes with macOS. One short run for each question; nothing stays behind.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::domain::arrange::{Answer, Arranger, Question};
use crate::domain::ports::Soon;

const RUNNER: &str =
    "/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc";
/// The longest one run may take. The agent waits this long at most; the voice never does.
const MOST: Duration = Duration::from_secs(2);
/// The largest question, in bytes: a program's arguments have a limit.
const MOST_ASKED: usize = 200_000;

const BEFORE: &str = include_str!("before.js");
/// Unchanged from elkjs 0.12.2; see `vendor/elkjs/README.md`.
const ELK: &str = include_str!("../../../vendor/elkjs/elk-worker.min.js");
const AFTER: &str = include_str!("after.js");

#[derive(Debug, thiserror::Error)]
enum Trouble {
    #[error("the question is too large")]
    Large,
    #[error("no name for the script")]
    Name(#[from] getrandom::Error),
    #[error("the runner could not be used: {0}")]
    Run(#[from] std::io::Error),
    #[error("it took too long")]
    Slow,
    #[error("the runner failed")]
    Failed,
    #[error("the answer makes no sense")]
    Answer(#[from] serde_json::Error),
}

#[derive(Debug)]
pub(crate) struct Elk {
    runner: PathBuf,
    most: Duration,
}

impl Default for Elk {
    fn default() -> Self {
        Self {
            runner: RUNNER.into(),
            most: MOST,
        }
    }
}

/// The script on disk for one run, taken away with it.
struct Script(PathBuf);

impl Script {
    fn write() -> Result<Self, Trouble> {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;

        let name = getrandom::u64()?;
        let path = std::env::temp_dir().join(format!("doodle-elk-{name:016x}.js"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        let script = Self(path);
        for text in [BEFORE, ELK, AFTER] {
            file.write_all(text.as_bytes())?;
        }
        Ok(script)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

impl Elk {
    async fn ask(&self, question: &Question) -> Result<Option<Answer>, Trouble> {
        let asked = serde_json::to_string(question)?;
        if asked.len() > MOST_ASKED {
            return Err(Trouble::Large);
        }
        let script = Script::write()?;
        let run = Command::new(&self.runner)
            .arg(script.path())
            .args(["--", &asked])
            .env_clear()
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output();
        let out = tokio::time::timeout(self.most, run)
            .await
            .map_err(|_| Trouble::Slow)??;
        if !out.status.success() {
            return Err(Trouble::Failed);
        }
        Ok(serde_json::from_slice(&out.stdout)?)
    }
}

impl Arranger for Elk {
    fn arrange(&self, question: Question) -> Soon<'_, Option<Answer>> {
        Box::pin(async move {
            match self.ask(&question).await {
                Ok(answer) => answer,
                Err(why) => {
                    tracing::warn!(%why, "ELK set nothing out; we do it ourselves");
                    None
                }
            }
        })
    }
}

/// The answer for a test that has nothing else to wait for.
#[cfg(test)]
pub(crate) fn now(question: Question) -> Option<Answer> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let patient = Elk {
        most: Duration::from_secs(30),
        ..Elk::default()
    };
    runtime.block_on(patient.arrange(question))
}

#[cfg(test)]
mod tests;
