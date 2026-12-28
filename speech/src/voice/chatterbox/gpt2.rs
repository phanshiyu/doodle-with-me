//! The part of GPT-2's tokenizer that Chatterbox needs: text to ids, from the vocabulary and merge
//! list in the model's `tokenizer.json`. The same steps as `HuggingFace`'s: the few marks the voice
//! acts out are taken whole; the rest is cut into words, numbers, punctuation and spaces, each
//! written byte by byte in GPT-2's alphabet, and joined up pair by pair in the order of the merge
//! list. Two end marks close the sentence.

use std::collections::HashMap;

use super::json::Json;

/// The end mark, which the model's template puts twice after every sentence.
const END: i64 = 50_256;

/// The marks the voice acts out, when the agent writes them on purpose, and their ids. Anything
/// else in square brackets is read out as words.
pub(in crate::voice) const MARKS: [(&str, i64); 6] = [
    ("[clear throat]", 50_267),
    ("[sigh]", 50_268),
    ("[cough]", 50_270),
    ("[gasp]", 50_273),
    ("[chuckle]", 50_274),
    ("[laugh]", 50_275),
];

/// The endings GPT-2 splits off a word.
const ENDINGS: [&str; 7] = ["'s", "'t", "'re", "'ve", "'m", "'ll", "'d"];

pub(super) struct Gpt2 {
    ids: HashMap<String, i64>,
    ranks: HashMap<(String, String), usize>,
    /// How GPT-2 writes each byte.
    alphabet: [char; 256],
}

impl std::fmt::Debug for Gpt2 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gpt2").finish_non_exhaustive()
    }
}

impl Gpt2 {
    /// Reads `tokenizer.json`. `None` when it is not the shape of a GPT-2 one.
    pub(super) fn read(file: &str) -> Option<Self> {
        let all = Json::parse(file)?;
        let model = all.get("model")?;
        let ids = model
            .get("vocab")?
            .entries()?
            .iter()
            .map(|(token, id)| Some((token.clone(), id.number()?)))
            .collect::<Option<HashMap<_, _>>>()?;
        let ranks = model
            .get("merges")?
            .items()?
            .iter()
            .enumerate()
            .map(|(rank, pair)| match pair.items()? {
                [left, right] => Some(((left.text()?.to_owned(), right.text()?.to_owned()), rank)),
                _ => None,
            })
            .collect::<Option<HashMap<_, _>>>()?;
        Some(Self {
            ids,
            ranks,
            alphabet: alphabet(),
        })
    }

    /// The ids of a sentence, with the end marks.
    pub(super) fn encode(&self, sentence: &str) -> Vec<i64> {
        let mut ids = Vec::new();
        let mut rest = sentence;
        loop {
            let next = MARKS
                .iter()
                .filter_map(|&(mark, id)| rest.find(mark).map(|at| (at, mark, id)))
                .min_by_key(|&(at, ..)| at);
            let Some((at, mark, id)) = next else { break };
            let (before, after) = rest.split_at(at);
            self.plain(before, &mut ids);
            ids.push(id);
            rest = after.strip_prefix(mark).unwrap_or_default();
        }
        self.plain(rest, &mut ids);
        ids.extend([END, END]);
        ids
    }

    fn plain(&self, text: &str, ids: &mut Vec<i64>) {
        for piece in pieces(text) {
            let letters: Vec<String> = piece
                .bytes()
                .filter_map(|byte| self.alphabet.get(usize::from(byte)))
                .map(ToString::to_string)
                .collect();
            ids.extend(
                self.joined(letters)
                    .iter()
                    .filter_map(|token| self.ids.get(token)),
            );
        }
    }

    /// Byte pair encoding: the pair that comes first in the merge list is joined, everywhere it
    /// stands, until no pair is in the list.
    fn joined(&self, mut parts: Vec<String>) -> Vec<String> {
        loop {
            let best = parts
                .windows(2)
                .filter_map(|pair| match pair {
                    [left, right] => {
                        let pair = (left.clone(), right.clone());
                        self.ranks.get(&pair).map(|rank| (*rank, pair))
                    }
                    _ => None,
                })
                .min_by_key(|(rank, _)| *rank);
            let Some((_, (left, right))) = best else {
                return parts;
            };
            let mut next = Vec::with_capacity(parts.len());
            let mut all = parts.into_iter().peekable();
            while let Some(part) = all.next() {
                if part == left && all.peek() == Some(&right) {
                    all.next();
                    next.push(format!("{left}{right}"));
                } else {
                    next.push(part);
                }
            }
            parts = next;
        }
    }
}

/// GPT-2 writes each byte as one printable character: its own where it has one, and one from
/// U+0100 up where it does not.
fn alphabet() -> [char; 256] {
    let mut table = ['\0'; 256];
    let mut spare = 256_u32;
    for (byte, slot) in (0_u8..=255).zip(table.iter_mut()) {
        let own = matches!(byte, b'!'..=b'~' | 0xA1..=0xAC | 0xAE..=0xFF);
        *slot = if own {
            char::from(byte)
        } else {
            let made = char::from_u32(spare).unwrap_or('\0');
            spare = spare.saturating_add(1);
            made
        };
    }
    table
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Letter,
    Number,
    Space,
    Other,
}

fn kind(c: char) -> Kind {
    if c.is_alphabetic() {
        Kind::Letter
    } else if c.is_numeric() {
        Kind::Number
    } else if c.is_whitespace() {
        Kind::Space
    } else {
        Kind::Other
    }
}

/// GPT-2's pattern: an ending such as `'s`; a run of letters, of numbers or of other marks, each
/// with the space before it; spaces, all but the last when something follows.
fn pieces(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut pieces = Vec::new();
    let mut at = 0_usize;
    let run = |from: usize, of: Kind| {
        chars
            .iter()
            .skip(from)
            .take_while(|&&c| kind(c) == of)
            .count()
    };
    while let Some(&first) = chars.get(at) {
        let rest: String = chars.iter().skip(at).take(3).collect();
        let ending = ENDINGS.iter().find(|ending| rest.starts_with(**ending));
        let spaced = || {
            // A single space goes with what follows it.
            let lead = usize::from(
                first == ' '
                    && chars
                        .get(at.saturating_add(1))
                        .is_some_and(|&c| kind(c) != Kind::Space),
            );
            let start = at.saturating_add(lead);
            let of = chars.get(start).map_or(Kind::Space, |&c| kind(c));
            if of == Kind::Space {
                let spaces = run(at, Kind::Space);
                let more = chars.get(at.saturating_add(spaces)).is_some();
                if more && spaces > 1 {
                    spaces.saturating_sub(1)
                } else {
                    spaces
                }
            } else {
                run(start, of).saturating_add(lead)
            }
        };
        let length = ending.map_or_else(spaced, |ending| ending.len());
        let length = length.max(1);
        pieces.push(chars.iter().skip(at).take(length).collect());
        at = at.saturating_add(length);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ids from the real tokenizer (`tokenizers` 1.0.0 on the model's `tokenizer.json`).
    pub(in super::super) const VECTORS: [(&str, &[i64]); 8] = [
        ("Hello.", &[15496, 13, 50256, 50256]),
        ("Sure, look.", &[19457, 11, 804, 13, 50256, 50256]),
        (
            "For a normal person that's two hundred small writes, which is nothing at all.",
            &[
                1890, 257, 3487, 1048, 326, 338, 734, 3470, 1402, 6797, 11, 543, 318, 2147, 379,
                477, 13, 50256, 50256,
            ],
        ),
        (
            "[chuckle] Fair enough, let me show you.",
            &[50274, 7011, 1576, 11, 1309, 502, 905, 345, 13, 50256, 50256],
        ),
        (
            "  Two  spaces and 3.5 MB of S3 \u{2014} \u{e9}, na\u{ef}ve \u{201c}quotes\u{201d} & more!",
            &[
                220, 4930, 220, 9029, 290, 513, 13, 20, 10771, 286, 311, 18, 851, 38251, 11, 41492,
                564, 250, 421, 6421, 447, 251, 1222, 517, 0, 50256, 50256,
            ],
        ),
        (
            "We'll, I'd and they've.",
            &[1135, 1183, 11, 314, 1549, 290, 484, 1053, 13, 50256, 50256],
        ),
        (
            "Well [sigh] ok.",
            &[5779, 220, 50268, 12876, 13, 50256, 50256],
        ),
        (
            "The API's rate-limiter uses Redis_v7 (in us-east-1)\u{2026}",
            &[
                464, 7824, 338, 2494, 12, 2475, 2676, 3544, 2297, 271, 62, 85, 22, 357, 259, 514,
                12, 23316, 12, 16, 8, 1399, 50256, 50256,
            ],
        ),
    ];

    #[test]
    fn words_numbers_marks_and_spaces_are_cut_apart() {
        assert_eq!(
            pieces("We'll see  3.5 (ok) "),
            [
                "We", "'ll", " see", " ", " 3", ".", "5", " (", "ok", ")", " "
            ]
        );
    }

    /// Against the model's own file. Run with `DOODLE_MODELS=<dir> cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the tokenizer file, which is not in the repository"]
    fn the_ids_are_the_real_tokenizers() {
        let Some(given) = option_env!("DOODLE_MODELS") else {
            return;
        };
        let file = given
            .split(':')
            .map(|dir| std::path::Path::new(dir).join("chatterbox-turbo/tokenizer.json"))
            .find(|path| path.is_file());
        let gpt2 = file
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| Gpt2::read(&text));
        assert!(gpt2.is_some());
        let Some(gpt2) = gpt2 else { return };
        for (text, ids) in VECTORS {
            assert_eq!(gpt2.encode(text), ids, "{text}");
        }
    }
}
