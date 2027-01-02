//! The small log the app keeps of what it did: steps, versions, errors and numbers. Never a word
//! anybody said or drew, and never sound. One file of up to 1 MB and the one before it, readable
//! by this user only.
//!
//! Several processes write to it (the server and the apps it starts), so each line opens the file
//! afresh and the size is looked at each time.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::domain::home::LOG;

/// The most a log file grows to before the next line starts a new one.
pub(crate) const MOST_BYTES: u64 = 1_000_000;

/// A place for the log. Cheap to copy around.
#[derive(Debug, Clone)]
pub(crate) struct Log {
    folder: PathBuf,
}

impl Log {
    /// Makes the folder, closed to everybody else, if it isn't there.
    ///
    /// # Errors
    ///
    /// When the folder can't be made or set to be this user's only.
    pub(crate) fn open(folder: &Path) -> io::Result<Self> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        Ok(Self {
            folder: folder.to_owned(),
        })
    }

    pub(crate) fn writer(&self) -> Writer {
        Writer { log: self.clone() }
    }

    fn file(&self) -> PathBuf {
        self.folder.join(LOG)
    }

    fn older(&self) -> PathBuf {
        self.folder.join(format!("{LOG}.1"))
    }

    fn put(&self, bytes: &[u8]) -> io::Result<()> {
        let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let size = fs::metadata(self.file()).map_or(0, |found| found.len());
        if size > 0 && size.saturating_add(length) > MOST_BYTES {
            // The one before it goes, and what was written becomes the one before it.
            fs::rename(self.file(), self.older())?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(self.file())?;
        file.write_all(bytes)
    }
}

/// A line's worth of writing, for the logging library to fill.
#[derive(Debug)]
pub(crate) struct Writer {
    log: Log,
}

impl Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.log.put(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
