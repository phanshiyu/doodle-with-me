//! `doodle-with-me calls`: the calls saved in this project, and deleting the ones picked.

use std::path::{Path, PathBuf};

use super::Talk;
use super::files::date;

const FOLDER: &str = ".doodle-with-me";

#[derive(Debug)]
pub(super) struct Saved {
    pub(super) path: PathBuf,
    number: u32,
    bytes: u64,
}

fn size(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => size(&entry.path()),
            _ => entry.metadata().map_or(0, |found| found.len()),
        })
        .fold(0, u64::saturating_add)
}

/// The calls of this project, oldest first.
pub(super) fn saved(project: &Path) -> Vec<Saved> {
    let root = project.join(FOLDER);
    // A link would have us list, and delete, somewhere else.
    if !std::fs::symlink_metadata(&root).is_ok_and(|found| found.is_dir()) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut calls: Vec<Saved> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_prefix("call-")?.parse().ok()?;
            let path = entry.path();
            let bytes = size(&path);
            Some(Saved {
                path,
                number,
                bytes,
            })
        })
        .collect();
    calls.sort_by_key(|call| call.number);
    calls
}

/// Takes the folder of saved calls away too, once it holds no call. Whatever we didn't write stays.
pub(super) fn tidy(project: &Path) {
    let root = project.join(FOLDER);
    let left = std::fs::read_dir(&root).map(|entries| {
        entries
            .flatten()
            .all(|entry| entry.file_name() == ".gitignore")
    });
    if left.unwrap_or(false) {
        std::fs::remove_file(root.join(".gitignore")).ok();
        std::fs::remove_dir(root).ok();
    }
}

fn when(path: &Path) -> String {
    let path = path.to_string_lossy();
    date(&["-r", &path, "+%Y-%m-%d %H:%M"]).unwrap_or_else(|| "unknown".to_owned())
}

pub(super) fn run(project: &Path, talk: &mut Talk<'_>) -> Result<(), String> {
    let calls = saved(project);
    if calls.is_empty() {
        talk.say("No calls are saved in this folder. Run this in the project you talked about.");
        return Ok(());
    }
    for call in &calls {
        let size = call.bytes.div_ceil(1_000);
        talk.say(&format!(
            "  {}  {}  {size} kB",
            call.number,
            when(&call.path)
        ));
    }
    let answer = talk
        .ask("Delete which? Their numbers with spaces, or Enter to keep them all:")
        .unwrap_or_default();
    let picked: Vec<Option<&Saved>> = answer
        .split_whitespace()
        .map(|word| {
            let number: u32 = word.parse().ok()?;
            calls.iter().find(|call| call.number == number)
        })
        .collect();
    if picked.iter().any(Option::is_none) {
        return Err("That isn't one of the numbers, so nothing was deleted.".to_owned());
    }
    for call in picked.into_iter().flatten() {
        std::fs::remove_dir_all(&call.path)
            .map_err(|error| format!("cannot delete call {}: {error}", call.number))?;
        talk.say(&format!("Deleted call {}.", call.number));
    }
    tidy(project);
    Ok(())
}
