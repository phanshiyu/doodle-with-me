//! `SenseVoice`'s scores into text: the token table and greedy CTC decoding.
//!
//! The model writes something even for sound that holds no words, so a short reading it was not
//! sure of counts as nothing.

use super::super::Heard;

/// The CTC blank symbol.
const BLANK: usize = 0;
/// `SentencePiece`'s word-start marker.
const WORD_START: char = '\u{2581}';
/// Text of up to this many word tokens is short, and only short text is ever dropped.
const SHORT_WORDS: u16 = 3;
/// The least confidence short text needs. At 0.5 one short answer in eight never arrived
/// (`scripts/eval hearing`, practice half); what 0.3 lets through besides is marked as unsure.
const KEEP: f32 = 0.3;
/// From here on the words are reported as sure.
const SURE: f32 = 0.6;

/// The token strings, indexed by id.
#[derive(Debug)]
pub(super) struct Tokens {
    pieces: Vec<String>,
}

impl Tokens {
    /// Parses `tokens.txt`: one `piece id` pair per line, ids in order from 0.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let pieces = text
            .lines()
            .filter(|line| !line.is_empty())
            .enumerate()
            .map(|(expected, line)| {
                let (piece, id) = line.rsplit_once(' ')?;
                (id.parse() == Ok(expected)).then(|| piece.to_owned())
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { pieces })
    }

    pub(super) const fn len(&self) -> usize {
        self.pieces.len()
    }

    /// Reads rows of scores, one row per frame: the best token of every row, repeats merged,
    /// blanks and tags dropped.
    pub(super) fn read(&self, scores: &[f32]) -> Heard {
        let mut text = String::new();
        let mut previous = BLANK;
        // One confidence per word token: the highest among the frames merged into it.
        let mut confidences: Vec<f32> = Vec::new();
        let mut in_word = false;
        for row in scores.chunks_exact(self.len().max(1)) {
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
            let piece = self.pieces.get(best).map_or("", String::as_str);
            let tag = piece.starts_with("<|");
            in_word = !tag && piece.chars().any(char::is_alphanumeric);
            if !tag {
                text.push_str(&piece.replace(WORD_START, " "));
            }
            if in_word {
                confidences.push(probability_of(row, best));
            }
        }
        settle(&text, &confidences)
    }
}

fn settle(text: &str, confidences: &[f32]) -> Heard {
    let words = u16::try_from(confidences.len()).unwrap_or(u16::MAX);
    let mean = confidences.iter().sum::<f32>() / f32::from(words.max(1));
    if words == 0 || (words <= SHORT_WORDS && mean < KEEP) {
        return Heard::default();
    }
    Heard {
        text: text.split_whitespace().collect::<Vec<_>>().join(" "),
        sure: mean >= SURE,
    }
}

/// The index of the largest score; the first of equals.
fn best_of(row: &[f32]) -> usize {
    row.iter()
        .enumerate()
        .fold((0, f32::NEG_INFINITY), |(at, top), (index, value)| {
            if *value > top {
                (index, *value)
            } else {
                (at, top)
            }
        })
        .0
}

/// The softmax probability of the score at `index` of one row.
fn probability_of(row: &[f32], index: usize) -> f32 {
    let top = row.get(index).copied().unwrap_or(0.0);
    let total: f32 = row.iter().map(|value| (value - top).exp()).sum();
    total.recip()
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
        Tokens::parse(TABLE).map_or_else(Heard::default, |t| t.read(&rows(ids, lift)))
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

    #[test]
    fn a_token_table_with_gaps_is_refused() {
        assert!(Tokens::parse("a 0\nb 2\n").is_none());
        assert!(Tokens::parse("a\n").is_none());
    }
}
