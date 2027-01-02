use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;
use crate::domain::page::{Colour, Kind, Mark};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("dwm-files-{name}-{}", std::process::id()));
        assert!(fs::create_dir_all(&path).is_ok());
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn each_call_gets_its_own_folder_that_git_ignores() {
    let project = Scratch::new("calls");
    let mut first = open(&project.0);
    let mut second = open(&project.0);
    first.words(Who::You, "Add a \"queue\".");
    second.board(&[Shape::Mark(Mark {
        shape: "s1".to_owned(),
        kind: Kind::Box,
        x: 1,
        y: 2,
        width: 3,
        height: 4,
        label: "API".to_owned(),
        colour: Colour::Blue,
        ..Mark::new(Kind::Box, Colour::Blue)
    })]);
    let root = project.0.join(FOLDER);
    assert_eq!(read(root.join(".gitignore")), "*\n");
    assert_eq!(
        read(root.join("call-1/words.jsonl")),
        "{\"who\":\"you\",\"text\":\"Add a \\\"queue\\\".\"}\n"
    );
    assert!(read(root.join("call-2/board.json")).contains("\"label\":\"API\""));
    let mode = fs::metadata(root.join("call-1/words.jsonl")).map(|m| m.permissions().mode());
    assert_eq!(mode.map(|m| m & 0o777).ok(), Some(0o600));
    assert!(!project.0.join(".gitignore").exists());
}

#[test]
fn a_link_where_the_folder_should_be_is_refused() {
    let project = Scratch::new("link");
    let elsewhere = Scratch::new("elsewhere");
    assert!(symlink(&elsewhere.0, project.0.join(FOLDER)).is_ok());
    let mut files = open(&project.0);
    files.words(Who::You, "secret");
    assert!(files.trouble().is_some());
    assert_eq!(
        fs::read_dir(&elsewhere.0).map(Iterator::count).ok(),
        Some(0)
    );
}

#[test]
fn the_log_is_this_users_only_and_keeps_one_older_file() {
    let scratch = Scratch::new("log");
    let folder = scratch.0.join("Logs/doodle-with-me");
    let log = Log::open(&folder);
    assert!(log.is_ok());
    let Ok(log) = log else { return };
    let mode =
        |path: &Path| fs::metadata(path).map_or(0, |found| found.permissions().mode() & 0o777);
    let line = format!("{}\n", "x".repeat(99_999));
    for _ in 0..25 {
        assert!(log.writer().write_all(line.as_bytes()).is_ok());
    }
    let now = folder.join(crate::domain::home::LOG);
    let older = folder.join(format!("{}.1", crate::domain::home::LOG));
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&now), 0o600);
    assert_eq!(mode(&older), 0o600);
    // Never more than a megabyte in either, and nothing older than the one before.
    let size = |path: &Path| fs::metadata(path).map_or(0, |found| found.len());
    assert!(size(&now) <= log::MOST_BYTES);
    assert!(size(&older) <= log::MOST_BYTES);
    assert!(size(&older) > 0);
    assert!(
        !folder
            .join(format!("{}.2", crate::domain::home::LOG))
            .exists()
    );
    // 25 lines of 100,000 bytes: the two files hold the last 20 at most.
    assert!(size(&now) + size(&older) <= 2 * log::MOST_BYTES);
}

#[test]
fn a_log_folder_that_was_open_to_others_is_closed() {
    let scratch = Scratch::new("log-open");
    let folder = scratch.0.join("Logs");
    assert!(fs::create_dir_all(&folder).is_ok());
    assert!(fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).is_ok());
    assert!(Log::open(&folder).is_ok());
    let mode = fs::metadata(&folder).map_or(0, |found| found.permissions().mode() & 0o777);
    assert_eq!(mode, 0o700);
}
