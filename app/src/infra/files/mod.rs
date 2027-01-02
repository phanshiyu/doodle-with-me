//! Keeps each call in `.doodle-with-me/` in the project, written as things happen: the board and
//! the words, never sound.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

mod log;

use serde::Serialize;

pub(crate) use log::{Log, Writer as LogWriter};

use crate::domain::page::{Shape, Who};
use crate::domain::ports::Journal;

const FOLDER: &str = ".doodle-with-me";
/// The most calls one project keeps before the numbering gives up.
const MOST_CALLS: u32 = 100_000;

#[derive(Serialize)]
struct Line<'a> {
    who: Who,
    text: &'a str,
}

#[derive(Serialize)]
struct Board<'a> {
    shapes: &'a [Shape],
}

struct Open {
    folder: PathBuf,
    words: File,
    images: u32,
}

#[derive(Serialize)]
struct Image<'a> {
    id: &'a str,
    data: &'a str,
}

struct Files {
    open: Option<Open>,
    trouble: Option<String>,
}

fn folder(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}

/// A folder for a new call, numbered after the last.
fn prepare(project: &Path) -> io::Result<Open> {
    let root = project.join(FOLDER);
    match folder(&root) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    // A link would take what was said somewhere else.
    if !fs::symlink_metadata(&root)?.is_dir() {
        return Err(io::Error::other("it is not a folder"));
    }
    let ignore = root.join(".gitignore");
    if fs::symlink_metadata(&ignore).is_err() {
        create(&ignore)?.write_all(b"*\n")?;
    }
    for n in 1..MOST_CALLS {
        let call = root.join(format!("call-{n}"));
        match folder(&call) {
            Ok(()) => {
                let words = create(&call.join("words.jsonl"))?;
                return Ok(Open {
                    folder: call,
                    words,
                    images: 0,
                });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("there is no number left for the call"))
}

/// A new file only this user can read. Never one that is already there.
fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

impl Files {
    fn attempt(&mut self, write: impl FnOnce(&mut Open) -> io::Result<()>) {
        let Some(open) = &mut self.open else { return };
        if let Err(error) = write(open) {
            tracing::warn!(%error, "the call is no longer being saved");
            self.trouble = Some(format!("the call is no longer being saved: {error}"));
            self.open = None;
        }
    }
}

impl Journal for Files {
    fn words(&mut self, who: Who, text: &str) {
        self.attempt(|open| {
            let mut line = serde_json::to_vec(&Line { who, text })?;
            line.push(b'\n');
            open.words.write_all(&line)
        });
    }

    fn board(&mut self, shapes: &[Shape]) {
        self.attempt(|open| {
            let json = serde_json::to_vec(&Board { shapes })?;
            let next = open.folder.join("board.json.new");
            match fs::remove_file(&next) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            create(&next)?.write_all(&json)?;
            fs::rename(next, open.folder.join("board.json"))
        });
    }

    fn image(&mut self, id: &str, data: &str) {
        self.attempt(|open| {
            // The id comes from the page, so it is inside the file and not its name.
            open.images = open.images.saturating_add(1);
            let json = serde_json::to_vec(&Image { id, data })?;
            create(&open.folder.join(format!("image-{}.json", open.images)))?.write_all(&json)
        });
    }

    fn trouble(&self) -> Option<String> {
        self.trouble.clone()
    }
}

/// Opens the files of a new call. When they can't be written the call goes on without them, and
/// `trouble` says why.
pub(crate) fn open(project: &Path) -> Box<dyn Journal> {
    let files = match prepare(project) {
        Ok(open) => Files {
            open: Some(open),
            trouble: None,
        },
        Err(error) => {
            tracing::warn!(%error, "the call will not be saved");
            Files {
                open: None,
                trouble: Some(format!("the call is not being saved: {error}")),
            }
        }
    };
    Box::new(files)
}

#[cfg(test)]
mod tests;
