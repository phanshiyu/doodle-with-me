//! English text to Kokoro phonemes, through the `espeak-ng` program.
//!
//! espeak-ng is GPL, so it runs as a process of its own and is never linked.

use std::io::Write;
use std::process::{Command, Stdio};

/// Where Homebrew and the system put the program. An app started from the desktop has a bare
/// `PATH`, so these are tried before the name.
const KNOWN_PLACES: [&str; 3] = [
    "/opt/homebrew/bin/espeak-ng",
    "/usr/local/bin/espeak-ng",
    "/usr/bin/espeak-ng",
];

/// espeak symbols that Kokoro spells differently, longest first so `ɜːɹ` wins over `ɜː`.
const REWRITES: [(&str, &str); 22] = [
    ("ɜːɹ", "ɜɹ"),
    ("ɚ", "əɹ"),
    ("ɝ", "ɜɹ"),
    ("ɜː", "ɜɹ"),
    ("aɪ", "I"),
    ("aʊ", "W"),
    ("eɪ", "A"),
    ("oʊ", "O"),
    ("əʊ", "O"),
    ("ɔɪ", "Y"),
    ("dʒ", "ʤ"),
    ("tʃ", "ʧ"),
    ("l̩", "ᵊl"),
    ("n̩", "ᵊn"),
    ("m̩", "ᵊm"),
    ("ɾ", "T"),
    ("ɫ", "l"),
    ("ɐ", "ə"),
    ("ʔ", "t"),
    ("r", "ɹ"),
    ("ː", ""),
    ("\u{361}", ""),
];

/// Turns espeak-ng's en-us IPA into Kokoro's phoneme set.
fn to_kokoro(ipa: &str) -> String {
    REWRITES
        .iter()
        .fold(ipa.to_owned(), |text, (from, to)| text.replace(from, to))
}

/// Kokoro phonemes for a clause without punctuation. `None` when espeak-ng cannot be run.
pub(super) fn phonemes(clause: &str, language: &str) -> Option<String> {
    let program = KNOWN_PLACES
        .into_iter()
        .find(|place| std::path::Path::new(place).is_file())
        .unwrap_or("espeak-ng");
    let mut child = Command::new(program)
        .args(["-q", "--ipa", "-v", language, "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // espeak-ng 1.52 drops the last character of a line without a newline. A line break inside
    // the text would make two results, so those become spaces.
    let line = format!("{}\n", clause.replace(['\n', '\r'], " "));
    let written = child.stdin.take()?.write_all(line.as_bytes());
    // Waited for even after a failed write, so no dead process is left behind.
    let output = child.wait_with_output().ok()?;
    if written.is_err() || !output.status.success() {
        return None;
    }
    let ipa = String::from_utf8(output.stdout).ok()?;
    Some(to_kokoro(
        &ipa.split_whitespace().collect::<Vec<_>>().join(" "),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn espeak_symbols_become_kokoro_ones() {
        assert_eq!(to_kokoro("həlˈoʊ"), "həlˈO");
        assert_eq!(to_kokoro("tʃˈɪldrɛn"), "ʧˈɪldɹɛn");
        assert_eq!(to_kokoro("bˈʌɾɚ sˈiː"), "bˈʌTəɹ sˈi");
    }

    #[test]
    fn the_last_character_of_a_clause_is_not_dropped() {
        let today = phonemes("today", "en-us").unwrap_or_default();
        assert!(today.ends_with('A'), "{today}");
    }
}
