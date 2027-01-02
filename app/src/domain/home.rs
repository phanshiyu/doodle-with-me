//! Where doodle-with-me keeps what is its own: one folder, under the user's Library.

use std::path::{Path, PathBuf};

/// The folder, for a user whose home this is.
pub(crate) fn support(home: &Path) -> PathBuf {
    home.join("Library/Application Support/doodle-with-me")
}

/// The folder of the small log the app keeps, for a user whose home this is.
pub(crate) fn logs(home: &Path) -> PathBuf {
    home.join("Library/Logs/doodle-with-me")
}

/// The log's file name. The one before it has `.1` after it.
pub(crate) const LOG: &str = "doodle-with-me.log";
