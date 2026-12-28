//! The list of models (`speech/models.json`, compiled in), the choice from it, fetching the chosen
//! ones, and the check that the files are the pinned ones.

pub(crate) mod fetch;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

const LIST: &str = include_str!("../../models.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Slot {
    Ears,
    Words,
    Voice,
}

impl Slot {
    const fn name(self) -> &'static str {
        match self {
            Self::Ears => "ears",
            Self::Words => "words",
            Self::Voice => "voice",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    defaults: Picks,
    models: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    slot: Slot,
    adapter: String,
    /// Who made it, as its licence wants it said.
    by: String,
    /// Said here so a model cannot be listed without somebody having looked.
    licence: String,
    /// Where that licence can be read.
    licence_url: String,
    files: BTreeMap<String, Pinned>,
    #[serde(default)]
    settings: BTreeMap<String, String>,
}

/// A file below the models folder and its SHA-256.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pinned {
    path: String,
    /// In bytes.
    size: u64,
    sha256: String,
    /// Where it is downloaded from, at one fixed revision.
    url: String,
}

/// The names asked for, one per slot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Picks {
    pub(crate) ears: Option<String>,
    pub(crate) words: Option<String>,
    pub(crate) voice: Option<String>,
    /// The speech to text model asked when the one above finds no words in real speech.
    pub(crate) backup: Option<String>,
    /// The voice for a computer that the default one is too big or too slow for. Only the list
    /// has it: a voice asked for by name is used whatever it takes.
    pub(crate) voice_fallback: Option<String>,
}

/// A chosen model whose files have been checked.
#[derive(Debug)]
pub(crate) struct Model {
    pub(crate) name: String,
    pub(crate) adapter: String,
    pub(crate) files: BTreeMap<String, PathBuf>,
    pub(crate) settings: BTreeMap<String, String>,
}

/// One model per slot.
#[derive(Debug)]
pub(crate) struct Chosen {
    pub(crate) ears: Model,
    pub(crate) words: Model,
    pub(crate) voice: Model,
    /// None when it is the same model as `words`.
    pub(crate) backup: Option<Model>,
    /// The voice to use if `voice` turns out too slow here. None when a voice was asked for.
    pub(crate) spare_voice: Option<Model>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum DownloadError {
    #[error(transparent)]
    List(#[from] ModelsError),
    #[error(transparent)]
    Fetch(#[from] fetch::FetchError),
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ModelsError {
    #[error("the list of models cannot be read: {0}")]
    BadList(#[from] serde_json::Error),
    #[error("there is no {slot} model called {name}")]
    Unknown { slot: &'static str, name: String },
    #[error("model {model}: {file} is missing or cannot be read")]
    Missing { model: String, file: String },
    #[error("model {model}: {file} is not the pinned file")]
    Mismatch { model: String, file: String },
}

/// The models picked, or the defaults, with every file hashed. That reads them whole, which
/// takes under a second. A file is taken from the first folder that has it.
pub(crate) fn choose(dirs: &[PathBuf], picks: &Picks) -> Result<Chosen, ModelsError> {
    let [ears, words, voice] = slots(picks)?;
    let backup = backup(picks, &words)?;
    // All names are known before the slow part.
    Ok(Chosen {
        ears: check(dirs, ears)?,
        words: check(dirs, words)?,
        voice: check(dirs, voice)?,
        backup: backup.map(|entry| check(dirs, entry)).transpose()?,
        spare_voice: spare_voice(picks)?
            .map(|entry| check(dirs, entry))
            .transpose()?,
    })
}

fn slots(picks: &Picks) -> Result<[Entry; 3], ModelsError> {
    let mut list: List = serde_json::from_str(LIST)?;
    Ok([
        take(&mut list, Slot::Ears, picks.ears.as_deref())?,
        take(&mut list, Slot::Words, picks.words.as_deref())?,
        take(&mut list, Slot::Voice, picks.voice.as_deref())?,
    ])
}

/// The second speech to text model, if it is another one than `words`.
fn backup(picks: &Picks, words: &Entry) -> Result<Option<Entry>, ModelsError> {
    let mut list: List = serde_json::from_str(LIST)?;
    let Some(name) = picks.backup.as_ref().or(list.defaults.backup.as_ref()) else {
        return Ok(None);
    };
    if *name == words.name {
        return Ok(None);
    }
    let name = name.clone();
    take(&mut list, Slot::Words, Some(&name)).map(Some)
}

/// The smaller voice, kept at hand while the default one is in use.
fn spare_voice(picks: &Picks) -> Result<Option<Entry>, ModelsError> {
    let mut list: List = serde_json::from_str(LIST)?;
    let Some(name) = list.defaults.voice_fallback.clone() else {
        return Ok(None);
    };
    if picks.voice.is_some() || list.defaults.voice.as_ref() == Some(&name) {
        return Ok(None);
    }
    take(&mut list, Slot::Voice, Some(&name)).map(Some)
}

/// The same picks on a computer too small for the default voice: the fallback is the voice.
pub(crate) fn for_a_small_computer(picks: &Picks) -> Result<Picks, ModelsError> {
    let list: List = serde_json::from_str(LIST)?;
    let mut picks = picks.clone();
    picks.voice = picks.voice.or(list.defaults.voice_fallback);
    Ok(picks)
}

/// Every model these picks use.
fn chosen(picks: &Picks) -> Result<Vec<Entry>, ModelsError> {
    let [ears, words, voice] = slots(picks)?;
    let backup = backup(picks, &words)?;
    let spare = spare_voice(picks)?;
    Ok([ears, words, voice]
        .into_iter()
        .chain(backup)
        .chain(spare)
        .collect())
}

const fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

/// The folders to look in: those given, and `<first>-extra` beside the first if there is one, so
/// that models fetched by hand need not go into a folder somebody else owns.
pub(crate) fn with_extra(given: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = given.to_vec();
    let extra = given.first().and_then(|first| {
        let mut name = first.file_name()?.to_os_string();
        name.push("-extra");
        Some(first.with_file_name(name))
    });
    dirs.extend(extra.filter(|extra| extra.is_dir() && !given.contains(extra)));
    dirs
}

/// The chosen models in words: name, maker, licence, and how much is still to be downloaded.
pub(crate) fn describe(dirs: &[PathBuf], picks: &Picks) -> Result<Vec<String>, ModelsError> {
    let mut lines = Vec::new();
    let mut missing = 0_u64;
    for entry in chosen(picks)? {
        let size: u64 = entry.files.values().map(|file| file.size).sum();
        let need: u64 = entry
            .files
            .values()
            // Only the size is looked at here. The fingerprint is checked before use.
            .filter(|file| {
                !dirs.iter().any(|dir| {
                    std::fs::metadata(dir.join(&file.path))
                        .is_ok_and(|found| found.len() == file.size)
                })
            })
            .map(|file| file.size)
            .sum();
        missing = missing.saturating_add(need);
        let state = if entry.files.is_empty() {
            "inside the program".to_owned()
        } else if need == 0 {
            format!("{} MB, already here", megabytes(size))
        } else {
            format!("{} MB to download", megabytes(size))
        };
        lines.push(format!("{}: {state}", entry.name));
        lines.push(format!("    {}", entry.by));
        lines.push(format!("    {}: {}", entry.licence, entry.licence_url));
    }
    lines.push(format!("Still to download: {} MB", megabytes(missing)));
    Ok(lines)
}

/// Downloads into the first folder whatever of the chosen models no folder has.
pub(crate) fn download(
    curl: fetch::Curl<'_>,
    dirs: &[PathBuf],
    picks: &Picks,
    say: &mut dyn FnMut(&str),
) -> Result<(), DownloadError> {
    for entry in chosen(picks)? {
        for file in entry.files.values() {
            say(&format!("{}: {}", entry.name, file.path));
            let wanted = fetch::Wanted {
                path: &file.path,
                url: &file.url,
                size: file.size,
                sha256: &file.sha256,
            };
            // A file another folder already has is not fetched again.
            let elsewhere = dirs
                .iter()
                .skip(1)
                .any(|dir| fetch::is(&dir.join(&file.path), &file.sha256));
            if let (false, Some(first)) = (elsewhere, dirs.first()) {
                fetch::one(curl, first, wanted)?;
            }
        }
    }
    if let Some(first) = dirs.first() {
        leave(first, picks)?;
    }
    Ok(())
}

/// Once everything chosen is there, an update deletes the models of ours it no longer uses. They
/// are large. A folder that is a link belongs to somebody else.
fn leave(dir: &Path, picks: &Picks) -> Result<(), ModelsError> {
    if std::fs::symlink_metadata(dir).is_ok_and(|found| found.is_dir()) {
        let used = chosen(picks)?;
        let files = used.iter().flat_map(|entry| entry.files.values());
        let kept: BTreeSet<String> = files.map(|file| file.path.clone()).collect();
        clear(dir, &kept)?;
    }
    Ok(())
}

/// Deletes the model files we list, but for those kept, and the folders that leaves empty.
fn clear(dir: &Path, kept: &BTreeSet<String>) -> Result<(), ModelsError> {
    let list: List = serde_json::from_str(LIST)?;
    let mut folders = Vec::new();
    for file in list.models.iter().flat_map(|entry| entry.files.values()) {
        if kept.contains(&file.path) {
            continue;
        }
        let path = dir.join(&file.path);
        for gone in [fetch::part(&path), path.clone()] {
            // Most are not there.
            std::fs::remove_file(gone).ok();
        }
        folders.extend(
            path.ancestors()
                .skip(1)
                .take_while(|folder| folder.starts_with(dir) && *folder != dir)
                .map(Path::to_path_buf),
        );
    }
    // Deepest first. One with something else in it stays.
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.as_os_str().len()));
    for folder in folders {
        std::fs::remove_dir(folder).ok();
    }
    Ok(())
}

/// Takes the model files we list out of the folder, and the folder if nothing else is in it. A
/// folder that is only a link to somewhere else loses the link, never what it points at. Says what
/// was left.
pub(crate) fn remove(dir: &Path) -> Result<Option<String>, ModelsError> {
    let Ok(found) = std::fs::symlink_metadata(dir) else {
        return Ok(None);
    };
    if found.is_symlink() {
        return Ok(Some(match std::fs::remove_file(dir) {
            Ok(()) => "the models folder was a link; the link is gone, the files it pointed at are not ours to delete".to_owned(),
            Err(error) => format!("the link to the models could not be removed: {error}"),
        }));
    }
    clear(dir, &BTreeSet::new())?;
    std::fs::remove_dir(dir).ok();
    Ok(dir.exists().then(|| {
        "there is something in the models folder that we didn't put there, so it stays".to_owned()
    }))
}

/// Every voice in the list, for the tests that try them all.
#[cfg(test)]
pub(crate) fn voices() -> Vec<String> {
    listed(Slot::Voice)
}

/// Every speech to text model in the list.
#[cfg(test)]
pub(crate) fn recognisers() -> Vec<String> {
    listed(Slot::Words)
}

#[cfg(test)]
fn listed(slot: Slot) -> Vec<String> {
    serde_json::from_str::<List>(LIST)
        .map(|list| {
            list.models
                .into_iter()
                .filter(|entry| entry.slot == slot)
                .map(|entry| entry.name)
                .collect()
        })
        .unwrap_or_default()
}

fn take(list: &mut List, slot: Slot, asked: Option<&str>) -> Result<Entry, ModelsError> {
    let default = match slot {
        Slot::Ears => &list.defaults.ears,
        Slot::Words => &list.defaults.words,
        Slot::Voice => &list.defaults.voice,
    };
    let name = asked.or(default.as_deref()).unwrap_or_default().to_owned();
    let at = list
        .models
        .iter()
        .position(|entry| entry.slot == slot && entry.name == name)
        .ok_or_else(|| ModelsError::Unknown {
            slot: slot.name(),
            name,
        })?;
    Ok(list.models.remove(at))
}

fn check(dirs: &[PathBuf], entry: Entry) -> Result<Model, ModelsError> {
    tracing::info!(model = %entry.name, licence = %entry.licence, "checking model");
    let mut files = BTreeMap::new();
    for (key, pinned) in &entry.files {
        let path = dirs
            .iter()
            .map(|dir| dir.join(&pinned.path))
            .find(|path| path.is_file())
            .ok_or_else(|| ModelsError::Missing {
                model: entry.name.clone(),
                file: pinned.path.clone(),
            })?;
        let found = File::open(&path)
            .and_then(hash)
            .map_err(|_| ModelsError::Missing {
                model: entry.name.clone(),
                file: pinned.path.clone(),
            })?;
        if found != pinned.sha256 {
            return Err(ModelsError::Mismatch {
                model: entry.name,
                file: pinned.path.clone(),
            });
        }
        files.insert(key.clone(), path);
    }
    Ok(Model {
        name: entry.name,
        adapter: entry.adapter,
        files,
        settings: entry.settings,
    })
}

/// The SHA-256 of everything `input` holds, in lower-case hex.
fn hash(mut input: impl Read) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(buffer.get(..read).unwrap_or_default());
    }
    let mut hex = String::new();
    for byte in hasher.finalize() {
        write!(hex, "{byte:02x}").map_err(std::io::Error::other)?;
    }
    Ok(hex)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Option<List> {
        serde_json::from_str(LIST).ok()
    }

    #[test]
    fn the_shipped_list_reads_and_its_defaults_are_in_it() {
        let mut list = list();
        assert!(list.is_some());
        if let Some(list) = list.as_mut() {
            for slot in [Slot::Ears, Slot::Words, Slot::Voice] {
                assert!(take(list, slot, None).is_ok());
            }
        }
    }

    #[test]
    fn names_are_not_repeated_and_hashes_are_whole() {
        let list = list();
        assert!(list.is_some());
        let Some(list) = list else { return };
        let mut names: Vec<&str> = list.models.iter().map(|m| m.name.as_str()).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
        for file in list.models.iter().flat_map(|m| m.files.values()) {
            assert_eq!(file.sha256.len(), 64, "{}", file.path);
        }
    }

    #[test]
    fn every_file_has_one_address_at_one_revision() {
        let list = list();
        assert!(list.is_some());
        let Some(list) = list else { return };
        for entry in &list.models {
            assert!(entry.licence_url.starts_with("https://"), "{}", entry.name);
            for file in entry.files.values() {
                assert!(file.size > 0);
                // A commit, so the file behind the address can't be swapped.
                let revision = file
                    .url
                    .split_once("/resolve/")
                    .and_then(|(_, rest)| rest.split_once('/'));
                assert!(
                    revision.is_some_and(|(commit, _)| commit.len() == 40
                        && commit.bytes().all(|byte| byte.is_ascii_hexdigit())),
                    "{}",
                    file.url
                );
                assert!(file.url.starts_with("https://huggingface.co/"));
            }
        }
    }

    #[test]
    fn what_is_still_to_download_is_said() {
        let lines = describe(&["/nonexistent".into()], &Picks::default()).unwrap_or_default();
        assert_eq!(
            lines.last().map(String::as_str),
            Some("Still to download: 1383 MB")
        );
        assert!(lines.iter().any(|line| line.contains("Parakeet Unified")));
    }

    /// Somebody who has the voice already, as after the first beta, is told of the new model only.
    #[test]
    fn what_is_already_there_is_not_downloaded_again() {
        let dir = std::env::temp_dir().join(format!("dwm-update-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let Some(list) = list() else { return };
        let voice = list
            .models
            .iter()
            .find(|entry| entry.name == "kokoro-heart");
        assert!(voice.is_some());
        for file in voice.iter().flat_map(|entry| entry.files.values()) {
            let path = dir.join(&file.path);
            assert!(
                path.parent()
                    .is_some_and(|p| std::fs::create_dir_all(p).is_ok())
            );
            // Only the size is looked at, so an empty file made that long will do.
            assert!(File::create(&path).is_ok_and(|made| made.set_len(file.size).is_ok()));
        }
        let lines = describe(std::slice::from_ref(&dir), &Picks::default()).unwrap_or_default();
        assert_eq!(
            lines.last().map(String::as_str),
            Some("Still to download: 1290 MB")
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn removing_takes_only_the_files_we_list() {
        let root = std::env::temp_dir().join(format!("dwm-models-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let models = root.join("models");
        assert!(std::fs::create_dir_all(models.join("kokoro/voices")).is_ok());
        assert!(std::fs::write(models.join("kokoro/voices/af_heart.bin"), "x").is_ok());
        assert!(std::fs::write(models.join("kokoro/model_quantized.onnx.part"), "x").is_ok());
        assert_eq!(remove(&models).ok(), Some(None));
        assert!(!models.exists());

        assert!(std::fs::create_dir_all(models.join("kokoro")).is_ok());
        assert!(std::fs::write(models.join("kokoro/mine"), "x").is_ok());
        assert!(remove(&models).is_ok_and(|left| left.is_some()));
        assert!(models.join("kokoro/mine").exists());

        // Somebody else's folder behind a link is not ours to empty.
        let link = root.join("link");
        assert!(std::fs::create_dir_all(models.join("sensevoice")).is_ok());
        assert!(std::fs::write(models.join("sensevoice/tokens.txt"), "theirs").is_ok());
        assert!(std::os::unix::fs::symlink(&models, &link).is_ok());
        assert!(remove(&link).is_ok_and(|left| left.is_some()));
        assert!(!link.exists());
        assert!(models.join("sensevoice/tokens.txt").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn an_update_leaves_no_model_behind_that_it_no_longer_uses() {
        let root = std::env::temp_dir().join(format!("dwm-unused-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let models = root.join("models");
        for file in [
            "parakeet-tdt-0.6b-v2/encoder.int8.onnx",
            "parakeet-tdt-0.6b-v2/tokens.txt",
            "kokoro/voices/af_heart.bin",
            "kokoro/voices/am_michael.bin",
            "somebody/else",
        ] {
            let path = models.join(file);
            assert!(
                path.parent()
                    .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            );
            assert!(std::fs::write(path, "x").is_ok());
        }
        assert!(leave(&models, &Picks::default()).is_ok());
        assert!(!models.join("parakeet-tdt-0.6b-v2").exists());
        assert!(!models.join("kokoro/voices/am_michael.bin").exists());
        assert!(models.join("kokoro/voices/af_heart.bin").exists());
        assert!(models.join("somebody/else").exists());

        let link = root.join("link");
        assert!(std::fs::write(models.join("kokoro/voices/am_michael.bin"), "x").is_ok());
        assert!(std::os::unix::fs::symlink(&models, &link).is_ok());
        assert!(leave(&link, &Picks::default()).is_ok());
        assert!(models.join("kokoro/voices/am_michael.bin").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn an_unknown_name_is_refused_by_name() {
        let picks = Picks {
            voice: Some("nobody".to_owned()),
            ..Picks::default()
        };
        let error = choose(&["/nonexistent".into()], &picks).err();
        assert_eq!(
            error.map(|e| e.to_string()).as_deref(),
            Some("there is no voice model called nobody")
        );
    }

    #[test]
    fn a_missing_file_names_its_model() {
        let error = choose(&["/nonexistent".into()], &Picks::default()).err();
        assert!(
            matches!(error, Some(ModelsError::Missing { model, .. }) if model == "parakeet-unified")
        );
    }

    #[test]
    fn a_wrong_file_is_refused() {
        let entry = Entry {
            name: "m".to_owned(),
            slot: Slot::Words,
            adapter: "a".to_owned(),
            by: "b".to_owned(),
            licence: "MIT".to_owned(),
            licence_url: "l".to_owned(),
            files: BTreeMap::from([(
                "model".to_owned(),
                Pinned {
                    path: "Cargo.toml".to_owned(),
                    size: 0,
                    sha256: "00".to_owned(),
                    url: String::new(),
                },
            )]),
            settings: BTreeMap::new(),
        };
        let checked = check(
            &["/nonexistent".into(), env!("CARGO_MANIFEST_DIR").into()],
            entry,
        );
        assert!(matches!(checked, Err(ModelsError::Mismatch { .. })));
    }

    #[test]
    fn hashes_are_the_usual_ones() {
        assert_eq!(
            hash(&b"abc"[..]).ok().as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }
}
