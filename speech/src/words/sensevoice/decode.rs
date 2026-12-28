//! `SenseVoice`'s scores into text: the token table and greedy CTC decoding.
//!
//! The model writes something even for sound that holds no words, so a short reading it was not
//! sure of counts as nothing.

use super::super::Heard;
use super::super::text::{Bar, Tokens, WORD_START, best_of, probability_of, settle};

/// The CTC blank symbol.
const BLANK: usize = 0;
/// At 0.5 one short answer in eight never arrived (`scripts/eval hearing`, practice half); what
/// 0.3 lets through besides is marked as unsure.
const BAR: Bar = Bar {
    keep: 0.3,
    sure: 0.6,
};

/// Reads rows of scores, one row per frame: the best token of every row, repeats merged, blanks
/// and tags dropped.
pub(super) fn read(tokens: &Tokens, scores: &[f32]) -> Heard {
    let mut text = String::new();
    let mut previous = BLANK;
    // One confidence per word token: the highest among the frames merged into it.
    let mut confidences: Vec<f32> = Vec::new();
    let mut in_word = false;
    for row in scores.chunks_exact(tokens.len().max(1)) {
        let best = best_of(row);
        let repeat = best == previous;
        previous = best;
        if best == BLANK {
            continue;
        }
        if repeat {
            if in_word && let Some(last) = confidences.last_mut() {
                *last = last.max(probability_of(row, best));
            }
            continue;
        }
        let piece = tokens.piece(best);
        let tag = piece.starts_with("<|");
        in_word = !tag && piece.chars().any(char::is_alphanumeric);
        if !tag {
            text.push_str(&piece.replace(WORD_START, " "));
        }
        if in_word {
            confidences.push(probability_of(row, best));
        }
    }
    settle(&text, &confidences, BAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "<unk> 0\n<|en|> 1\n\u{2581}put 2\n\u{2581}a 3\nbox 4\n. 5\n";

    /// Rows that pick `ids`, each with the margin `lift` over the rest.
    fn rows(ids: &[usize], lift: f32) -> Vec<f32> {
        ids.iter()
            .flat_map(|&id| (0..6).map(move |at| if at == id { lift } else { 0.0 }))
            .collect()
    }

    fn read(ids: &[usize], lift: f32) -> Heard {
        Tokens::parse(TABLE).map_or_else(Heard::default, |t| super::read(&t, &rows(ids, lift)))
    }

    #[test]
    fn repeats_merge_and_blanks_and_tags_go() {
        let heard = read(&[1, 2, 2, 0, 3, 4, 0, 4, 5], 20.0);
        assert_eq!(heard.text, "put aboxbox.");
        assert!(heard.sure);
    }

    #[test]
    fn a_short_unsure_reading_is_nothing() {
        assert_eq!(read(&[2], 0.5), Heard::default());
        assert_eq!(read(&[5], 20.0), Heard::default());
    }

    #[test]
    fn a_longer_unsure_reading_is_kept_but_not_sure() {
        let heard = read(&[2, 3, 4, 2, 3], 0.5);
        assert_ne!(heard.text, "");
        assert!(!heard.sure);
    }
}
