//! The files setup touches: written whole or not at all, copied before they change, and a note of
//! what was done, so that it can be undone.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

/// What the last setup did.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Record {
    /// The program Claude Code was pointed at.
    pub(super) program: String,
    /// The permission in the settings is one we added.
    pub(super) permission: bool,
    /// The settings around our change, while nobody else has touched them since.
    #[serde(default)]
    pub(super) restore: Option<Restore>,
    /// The port of the local server, when Claude Code was given an address.
    #[serde(default)]
    pub(super) http: Option<u16>,
    /// The person asked for `--stdio`. Older records never say, as there was no such choice.
    #[serde(default)]
    pub(super) stdio: bool,
    /// The voice the person chose, if they chose one.
    #[serde(default)]
    pub(super) voice: Option<String>,
    /// The skill as we wrote it.
    #[serde(default)]
    pub(super) skill: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Restore {
    /// `None` when there was no file.
    pub(super) before: Option<String>,
    pub(super) after: String,
}

/// A folder only the user can open, and those above it.
pub(super) fn private_dir(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

/// The text, or `None` when there is no such file.
pub(super) fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Puts `text` at `path` in one step, so that there is never half a file. A file that was there
/// keeps its permissions, and a link keeps pointing where it did.
pub(super) fn write(path: &Path, text: &str) -> io::Result<()> {
    // Settings are often a link into a folder of dotfiles.
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let folder = real
        .parent()
        .ok_or_else(|| io::Error::other("it is in no folder"))?;
    fs::create_dir_all(folder)?;
    let mode = fs::metadata(&real).map_or(0o600, |found| found.permissions().mode() & 0o7777);
    let name = real.file_name().unwrap_or_default().to_string_lossy();
    let temporary = folder.join(format!(".{name}.doodle-{}", std::process::id()));
    let written = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        fs::rename(&temporary, &real)
    })();
    if written.is_err() {
        // It may never have been made.
        fs::remove_file(&temporary).ok();
    }
    written
}

/// What `/bin/date` says, for names and lists: the clock is not ours to read.
pub(super) fn date(arguments: &[&str]) -> Option<String> {
    let output = Command::new("/bin/date").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (output.status.success() && !text.is_empty()).then(|| text.to_owned())
}

/// Keeps a dated copy of `path` in `into`, if there is such a file.
pub(super) fn backup(path: &Path, into: &Path) -> io::Result<Option<PathBuf>> {
    let Some(text) = read(path)? else {
        return Ok(None);
    };
    private_dir(into)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.trim_start_matches('.');
    let stamp = date(&["+%Y-%m-%d_%H%M%S"]).unwrap_or_else(|| "undated".to_owned());
    for n in 1_u32..1_000 {
        let extra = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let copy = into.join(format!("{name}.{stamp}{extra}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&copy)
        {
            Ok(mut file) => {
                file.write_all(text.as_bytes())?;
                return Ok(Some(copy));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("there is no name left for a copy"))
}

pub(super) fn load(path: &Path) -> io::Result<Option<Record>> {
    read(path)?.map_or(Ok(None), |text| {
        serde_json::from_str(&text)
            .map(Some)
            .map_err(io::Error::from)
    })
}

pub(super) fn save(path: &Path, record: &Record) -> io::Result<()> {
    let text = serde_json::to_string_pretty(record).map_err(io::Error::from)?;
    write(path, &text)
}
