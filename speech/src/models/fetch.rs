//! Getting one model file: from its one address, carried on after a break, checked against its
//! fingerprint, and moved into place only when it is whole.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What does the downloading: macOS's own `curl`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Curl<'a> {
    pub(crate) program: &'a str,
    /// What `curl` may speak, also after being sent on.
    pub(crate) protocols: &'a str,
}

pub(crate) const CURL: Curl<'static> = Curl {
    program: "/usr/bin/curl",
    protocols: "=https",
};

/// One file to have.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wanted<'a> {
    /// Below the models folder.
    pub(crate) path: &'a str,
    pub(crate) url: &'a str,
    pub(crate) size: u64,
    pub(crate) sha256: &'a str,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum FetchError {
    #[error("{file} cannot be written: {error}")]
    Write { file: String, error: io::Error },
    #[error("{file} did not arrive whole. Run it again and it carries on where it stopped")]
    Broken { file: String },
    #[error("{file} is not the file we checked, so it was thrown away")]
    Wrong { file: String },
}

/// Where a file waits until it is whole.
pub(crate) fn part(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

pub(super) fn is(path: &Path, sha256: &str) -> bool {
    File::open(path)
        .and_then(super::hash)
        .is_ok_and(|found| found == sha256)
}

/// Makes sure the file is there and is the right one. Says whether it had to be downloaded.
///
/// # Errors
///
/// When it can't be had. What did arrive of a broken download is kept.
pub(crate) fn one(curl: Curl<'_>, dir: &Path, wanted: Wanted<'_>) -> Result<bool, FetchError> {
    let target = dir.join(wanted.path);
    if is(&target, wanted.sha256) {
        return Ok(false);
    }
    let write = |error| FetchError::Write {
        file: wanted.path.to_owned(),
        error,
    };
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(write)?;
    }
    let part = part(&target);
    let have = fs::metadata(&part).map_or(0, |found| found.len());
    if have > wanted.size {
        fs::remove_file(&part).map_err(write)?;
    }
    if have != wanted.size {
        let done = Command::new(curl.program)
            .args(["--fail", "--location", "--tlsv1.2", "--retry", "3"])
            .args(["--proto", curl.protocols, "--proto-redir", curl.protocols])
            .args(["--progress-bar", "--continue-at", "-", "--output"])
            .arg(&part)
            .arg(wanted.url)
            .status();
        if !done.is_ok_and(|status| status.success()) {
            return Err(FetchError::Broken {
                file: wanted.path.to_owned(),
            });
        }
    }
    if !is(&part, wanted.sha256) {
        fs::remove_file(&part).map_err(write)?;
        return Err(FetchError::Wrong {
            file: wanted.path.to_owned(),
        });
    }
    fs::rename(&part, &target).map_err(write)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The SHA-256 of "0123456789".
    const SHA: &str = "84d89877f0d4041efb6bf91a16f0248f2fd573e6af05c19f96bedb9f882f7882";

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn scratch(name: &str) -> (Scratch, String) {
        let dir = std::env::temp_dir().join(format!("dwm-fetch-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        assert!(fs::create_dir_all(dir.join("models")).is_ok());
        assert!(fs::write(dir.join("source"), "0123456789").is_ok());
        let url = format!("file://{}", dir.join("source").display());
        (Scratch(dir), url)
    }

    const LOCAL: Curl<'static> = Curl {
        program: "/usr/bin/curl",
        protocols: "=file",
    };

    fn wanted(url: &str) -> Wanted<'_> {
        Wanted {
            path: "a/model",
            url,
            size: 10,
            sha256: SHA,
        }
    }

    #[test]
    fn a_file_is_fetched_once_and_left_alone_after() {
        let (dir, url) = scratch("once");
        let models = dir.0.join("models");
        assert!(one(LOCAL, &models, wanted(&url)).is_ok_and(|fetched| fetched));
        assert_eq!(
            fs::read_to_string(models.join("a/model")).ok().as_deref(),
            Some("0123456789")
        );
        assert!(!models.join("a/model.part").exists());
        assert!(one(LOCAL, &models, wanted(&url)).is_ok_and(|fetched| !fetched));
    }

    #[test]
    fn a_broken_download_carries_on_where_it_stopped() {
        let (dir, url) = scratch("resume");
        let models = dir.0.join("models");
        assert!(fs::create_dir_all(models.join("a")).is_ok());
        // What arrived before the break is kept, not asked for again.
        assert!(fs::write(models.join("a/model.part"), "01234").is_ok());
        assert!(fs::write(dir.0.join("source"), "xxxxx56789").is_ok());
        assert!(one(LOCAL, &models, wanted(&url)).is_ok());
        assert_eq!(
            fs::read_to_string(models.join("a/model")).ok().as_deref(),
            Some("0123456789")
        );
    }

    #[test]
    fn the_wrong_file_is_never_put_in_place() {
        let (dir, url) = scratch("wrong");
        let models = dir.0.join("models");
        assert!(fs::write(dir.0.join("source"), "9876543210").is_ok());
        let got = one(LOCAL, &models, wanted(&url));
        assert!(matches!(got, Err(FetchError::Wrong { .. })));
        assert!(!models.join("a/model").exists());
        assert!(!models.join("a/model.part").exists());
    }

    #[test]
    fn what_cannot_be_reached_says_so_and_leaves_nothing_in_place() {
        let (dir, _) = scratch("gone");
        let models = dir.0.join("models");
        let url = format!("file://{}", dir.0.join("nothing").display());
        let got = one(LOCAL, &models, wanted(&url));
        assert!(matches!(got, Err(FetchError::Broken { .. })));
        assert!(!models.join("a/model").exists());
    }

    #[test]
    fn only_https_is_spoken_outside_tests() {
        let (dir, url) = scratch("https");
        let got = one(CURL, &dir.0.join("models"), wanted(&url));
        assert!(matches!(got, Err(FetchError::Broken { .. })));
    }
}
