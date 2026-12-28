//! The list of models (`speech/models.json`, compiled in), the choice from it, and the check that
//! the chosen files are the pinned ones. Nothing is downloaded yet.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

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
    /// Said here so a model cannot be listed without somebody having looked.
    licence: String,
    files: BTreeMap<String, Pinned>,
    #[serde(default)]
    settings: BTreeMap<String, String>,
}

/// A file below the models folder and its SHA-256.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pinned {
    path: String,
    sha256: String,
}

/// The names asked for, one per slot.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Picks {
    pub(crate) ears: Option<String>,
    pub(crate) words: Option<String>,
    pub(crate) voice: Option<String>,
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
    let mut list: List = serde_json::from_str(LIST)?;
    let ears = take(&mut list, Slot::Ears, picks.ears.as_deref())?;
    let words = take(&mut list, Slot::Words, picks.words.as_deref())?;
    let voice = take(&mut list, Slot::Voice, picks.voice.as_deref())?;
    // All names are known before the slow part.
    Ok(Chosen {
        ears: check(dirs, ears)?,
        words: check(dirs, words)?,
        voice: check(dirs, voice)?,
    })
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
        assert!(matches!(error, Some(ModelsError::Missing { model, .. }) if model == "sensevoice"));
    }

    #[test]
    fn a_wrong_file_is_refused() {
        let entry = Entry {
            name: "m".to_owned(),
            slot: Slot::Words,
            adapter: "a".to_owned(),
            licence: "MIT".to_owned(),
            files: BTreeMap::from([(
                "model".to_owned(),
                Pinned {
                    path: "Cargo.toml".to_owned(),
                    sha256: "00".to_owned(),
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
