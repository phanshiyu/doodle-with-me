//! Where doodle-with-me keeps what is its own: one folder, under the user's Library.

use std::path::{Path, PathBuf};

/// The folder, for a user whose home this is.
pub(crate) fn support(home: &Path) -> PathBuf {
    home.join("Library/Application Support/doodle-with-me")
}
