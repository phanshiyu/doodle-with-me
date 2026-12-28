//! When each word is said. The model gives no times, so they are spread over the sound by the
//! letters each word has, with room after punctuation.

use doodle_speech_protocol::Word;

use super::gpt2::MARKS;

/// What one letter takes when the length is not known yet, measured on the voice.
const PER_LETTER_MS: u64 = 65;
/// Each word takes as long as this many letters on top of its own.
const WORD_LETTERS: u64 = 2;
/// The pause after a full stop and after a comma, in letters.
const STOP_LETTERS: u64 = 8;
const COMMA_LETTERS: u64 = 5;

/// A word, or a pause, with its share.
struct Piece {
    word: Option<String>,
    weight: u64,
}

fn pieces(text: &str) -> Vec<Piece> {
    let mut spoken = text.to_owned();
    for (mark, _) in MARKS {
        spoken = spoken.replace(mark, " ");
    }
    let mut pieces = Vec::new();
    for raw in spoken.split_whitespace() {
        let bare = raw.trim_matches(|c: char| !c.is_alphanumeric());
        if !bare.is_empty() {
            let letters = u64::try_from(bare.chars().count()).unwrap_or(u64::MAX);
            pieces.push(Piece {
                word: Some(bare.to_owned()),
                weight: letters.saturating_add(WORD_LETTERS),
            });
        }
        let pause = match raw.chars().next_back() {
            Some('.' | '!' | '?') => STOP_LETTERS,
            Some(',' | ';' | ':') => COMMA_LETTERS,
            _ => 0,
        };
        if pause > 0 {
            pieces.push(Piece {
                word: None,
                weight: pause,
            });
        }
    }
    // The pause at the very end is silence after the sentence.
    if pieces.last().is_some_and(|piece| piece.word.is_none()) {
        pieces.pop();
    }
    pieces
}

/// How long `text` is likely to take.
pub(super) fn guess_ms(text: &str) -> u64 {
    let letters: u64 = pieces(text).iter().map(|piece| piece.weight).sum();
    letters.saturating_mul(PER_LETTER_MS)
}

/// The words of `text` spread over `length_ms` of sound.
pub(super) fn words(text: &str, length_ms: u64) -> Vec<Word> {
    let pieces = pieces(text);
    let total: u64 = pieces.iter().map(|piece| piece.weight).sum();
    let at = |weight: u64| {
        weight
            .saturating_mul(length_ms)
            .checked_div(total)
            .unwrap_or(0)
    };
    let mut before = 0_u64;
    pieces
        .into_iter()
        .filter_map(|piece| {
            let start = before;
            before = before.saturating_add(piece.weight);
            piece.word.map(|text| Word {
                text,
                start_ms: at(start),
                end_ms: at(before),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_share_the_sound_by_their_letters_and_pauses() {
        let words = words("[chuckle] Yes, the database.", 2_100);
        let got: Vec<_> = words
            .iter()
            .map(|w| (w.text.as_str(), w.start_ms, w.end_ms))
            .collect();
        // Yes: 5 parts, comma: 5, the: 5, database: 10, of 25.
        assert_eq!(
            got,
            [
                ("Yes", 0, 420),
                ("the", 840, 1_260),
                ("database", 1_260, 2_100)
            ]
        );
    }

    #[test]
    fn marks_alone_have_no_words() {
        assert_eq!(words(" ... [sigh]", 500), []);
        assert_eq!(guess_ms(" ... "), 0);
    }
}
