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
        titled: false,
        points: Vec::new(),
        from: None,
        to: None,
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
