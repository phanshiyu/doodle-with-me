//! A sentence cut into chunks for the model, and the time of each word in the sound.
//!
//! The model runs once per chunk, so a chunk is how much work a sentence does before its first
//! sound. The text is cut at punctuation, which the model also uses for pauses.

/// The first chunk ends at the first mark once it has this many words.
const FIRST_WORDS: usize = 3;
/// A later chunk ends at a sentence mark, or once it holds this many words.
const CHUNK_WORDS: usize = 12;
/// No chunk holds more, mark or no mark. The model reads at most 510 symbols.
const MOST_WORDS: usize = 20;

/// Words to be said in one run of the model.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Text {
    pub(super) clauses: Vec<Clause>,
}

/// Words with no punctuation between them, and the mark that follows.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Clause {
    pub(super) words: Vec<String>,
    pub(super) mark: Option<char>,
}

impl Text {
    fn words(&self) -> usize {
        self.clauses.iter().map(|clause| clause.words.len()).sum()
    }
}

/// Cuts a sentence into chunks. A mark only counts before a space or at the end, so `3.5` and
/// `main.rs` stay whole.
pub(super) fn chunks(sentence: &str) -> Vec<Text> {
    let mut done: Vec<Text> = Vec::new();
    let mut chunk = Text::default();
    let mut words: Vec<String> = Vec::new();
    let mut all = sentence.split_whitespace().peekable();
    while let Some(raw) = all.next() {
        let bare = raw.trim_end_matches([',', '.', '!', '?', ';', ':']);
        let mark = raw.get(bare.len()..).and_then(|rest| rest.chars().next());
        if bare.chars().any(char::is_alphanumeric) {
            words.push(bare.to_owned());
        }
        let full = chunk.words().saturating_add(words.len()) >= MOST_WORDS;
        if mark.is_none() && !full && all.peek().is_some() {
            continue;
        }
        if words.is_empty() {
            continue;
        }
        chunk.clauses.push(Clause {
            words: std::mem::take(&mut words),
            mark,
        });
        let first_ready = done.is_empty() && chunk.words() >= FIRST_WORDS;
        let ended = matches!(mark, Some('.' | '!' | '?'));
        if first_ready || ended || full || chunk.words() >= CHUNK_WORDS {
            done.push(std::mem::take(&mut chunk));
        }
    }
    if !chunk.clauses.is_empty() {
        done.push(chunk);
    }
    done
}

/// How long a word or a pause takes, relative to the others in its chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Piece {
    /// `None` for a pause.
    pub(super) word: Option<String>,
    pub(super) weight: u64,
}

/// The weight of the pause a mark makes, in phonemes.
pub(super) const fn pause(mark: char) -> u64 {
    match mark {
        '.' | '!' | '?' => 6,
        _ => 4,
    }
}

/// Shares a clause's phonemes out among its words. espeak-ng joins some words ("of the") and
/// splits others ("25"); when the counts differ, the words' letters decide the shares.
pub(super) fn weigh(words: &[String], phonemes: &str) -> Vec<Piece> {
    let sounds = |group: &str| {
        let count = group.chars().filter(|c| !matches!(c, 'ˈ' | 'ˌ')).count();
        u64::try_from(count).unwrap_or(u64::MAX)
    };
    let groups: Vec<u64> = phonemes.split_whitespace().map(sounds).collect();
    let matched = groups.len() == words.len();
    let letters: Vec<u64> = words
        .iter()
        .map(|w| u64::try_from(w.chars().count()).unwrap_or(1).max(1))
        .collect();
    let all_letters: u64 = letters.iter().sum();
    let all_sounds: u64 = groups.iter().sum();
    words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let weight = if matched {
                groups.get(index).copied()
            } else {
                letters
                    .get(index)
                    .and_then(|n| n.saturating_mul(all_sounds).checked_div(all_letters))
            };
            Piece {
                word: Some(word.clone()),
                weight: weight.unwrap_or(1).max(1),
            }
        })
        .collect()
}

/// The start and end of each word when the pieces fill `from..to` milliseconds.
pub(super) fn times(pieces: &[Piece], from: u64, to: u64) -> Vec<(String, u64, u64)> {
    let total: u64 = pieces.iter().map(|piece| piece.weight).sum();
    let span = to.saturating_sub(from);
    let at = |weight: u64| {
        from.saturating_add(span.saturating_mul(weight).checked_div(total).unwrap_or(0))
    };
    let mut before = 0_u64;
    pieces
        .iter()
        .filter_map(|piece| {
            let start = before;
            before = before.saturating_add(piece.weight);
            let word = piece.word.clone()?;
            Some((word, at(start), at(before)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(sentence: &str) -> Vec<String> {
        chunks(sentence)
            .iter()
            .map(|chunk| {
                chunk
                    .clauses
                    .iter()
                    .map(|c| {
                        let mark = c.mark.map(String::from).unwrap_or_default();
                        format!("{}{mark}", c.words.join(" "))
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    #[test]
    fn the_first_chunk_is_short_and_later_ones_hold_more() {
        assert_eq!(
            said("So the queue goes here, between the two, and nothing else moves. Right?"),
            [
                "So the queue goes here,",
                "between the two, and nothing else moves.",
                "Right?"
            ]
        );
    }

    #[test]
    fn dots_inside_words_do_not_cut() {
        assert_eq!(
            said("Look at main.rs line 3.5 now"),
            ["Look at main.rs line 3.5 now"]
        );
    }

    #[test]
    fn a_long_run_without_marks_is_cut() {
        let long = "word ".repeat(45);
        let sizes: Vec<usize> = chunks(&long).iter().map(Text::words).collect();
        assert_eq!(sizes, [20, 20, 5]);
    }

    #[test]
    fn nothing_to_say_is_no_chunk() {
        assert_eq!(chunks(" ... "), []);
    }

    fn words(list: &str) -> Vec<String> {
        list.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn matching_groups_give_the_weights_and_stress_marks_take_no_time() {
        let pieces = weigh(&words("a queue"), "ɐ kjˈu");
        assert_eq!(pieces.iter().map(|p| p.weight).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(
            times(&pieces, 100, 500),
            [("a".to_owned(), 100, 200), ("queue".to_owned(), 200, 500)]
        );
    }

    #[test]
    fn joined_words_fall_back_to_letters() {
        let pieces = weigh(&words("of the"), "ʌvðə");
        assert_eq!(pieces.iter().map(|p| p.weight).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn a_pause_takes_time_but_is_not_a_word() {
        let pieces = [
            Piece {
                word: Some("yes".to_owned()),
                weight: 3,
            },
            Piece {
                word: None,
                weight: pause(','),
            },
            Piece {
                word: Some("no".to_owned()),
                weight: 3,
            },
        ];
        assert_eq!(
            times(&pieces, 0, 1_000),
            [("yes".to_owned(), 0, 300), ("no".to_owned(), 700, 1_000)]
        );
    }
}
