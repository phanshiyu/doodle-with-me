//! What every recogniser needs to turn its tokens into words: the token table, how sure a
//! probability makes us, and when a reading counts as nothing.
//!
//! A model writes something even for sound that holds no words, so a short reading it was not
//! sure of counts as nothing.

use super::Heard;

/// `SentencePiece`'s word-start marker.
pub(super) const WORD_START: char = '\u{2581}';
/// Text of up to this many word tokens is short, and only short text is ever dropped.
const SHORT_WORDS: u16 = 3;

/// How sure a model has to be. Models differ in how sure they sound, so each has its own.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bar {
    /// The least confidence short text needs.
    pub(super) keep: f32,
    /// From here on the words are reported as sure.
    pub(super) sure: f32,
}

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

    pub(super) fn piece(&self, id: usize) -> &str {
        self.pieces.get(id).map_or("", String::as_str)
    }
}

/// The reading, given its text and one confidence per word token.
pub(super) fn settle(text: &str, confidences: &[f32], bar: Bar) -> Heard {
    let words = u16::try_from(confidences.len()).unwrap_or(u16::MAX);
    let mean = confidences.iter().sum::<f32>() / f32::from(words.max(1));
    if words == 0 || (words <= SHORT_WORDS && mean < bar.keep) {
        return Heard::default();
    }
    Heard {
        text: text.split_whitespace().collect::<Vec<_>>().join(" "),
        sure: mean >= bar.sure,
    }
}

/// The index of the largest score; the first of equals.
pub(super) fn best_of(row: &[f32]) -> usize {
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
pub(super) fn probability_of(row: &[f32], index: usize) -> f32 {
    let top = row.get(index).copied().unwrap_or(0.0);
    let total: f32 = row.iter().map(|value| (value - top).exp()).sum();
    total.recip()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_table_with_gaps_is_refused() {
        assert!(Tokens::parse("a 0\nb 2\n").is_none());
        assert!(Tokens::parse("a\n").is_none());
    }
}
