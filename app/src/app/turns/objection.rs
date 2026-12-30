//! Whether a remark objects to what the agent was doing: "no, wait", "undo that", "put it
//! somewhere else instead". It decides what happens to a drawing the person's talking held up: an
//! objection takes it back, anything else lets it be finished.
//!
//! This is words only. It is a table, so a wrong call is a line to add to the tests, not a bug
//! to hunt.

use super::words::{scrap, split};

/// How many of the first words count as "near the start".
const NEAR: usize = 5;
/// The letters a remark in another language needs to be longer than a scrap, since such a remark
/// may have no spaces to count words by.
const MOST_LETTERS_OF_A_SCRAP: usize = 6;

/// Words that object by themselves.
const ALONE: &[&str] = &[
    "no", "nope", "don't", "dont", "stop", "wait", "undo", "remove", "wrong", "instead", "actually",
];
/// Two words that object together.
const PAIRS: &[(&str, &str)] = &[
    ("hang", "on"),
    ("hold", "on"),
    ("not", "that"),
    ("not", "there"),
    ("not", "this"),
    ("not", "those"),
    ("not", "these"),
    ("not", "here"),
    ("not", "it"),
    ("not", "a"),
    ("not", "an"),
    ("not", "the"),
    ("never", "mind"),
    ("do", "not"),
];
/// What comes after an objecting word and makes it harmless: "no problem", "I don't mind".
const HARMLESS: &[(&str, &str)] = &[
    ("no", "problem"),
    ("no", "worries"),
    ("no", "rush"),
    ("no", "hurry"),
    ("no", "doubt"),
    ("don't", "mind"),
    ("don't", "worry"),
    ("don't", "stop"),
    ("dont", "mind"),
    ("dont", "worry"),
    ("dont", "stop"),
];

/// Whether a remark is not in English: more of its letters are not plain ones than are.
fn elsewhere(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic());
    let (plain, other) = letters.fold((0_usize, 0_usize), |(plain, other), c| {
        if c.is_ascii_alphabetic() {
            (plain.saturating_add(1), other)
        } else {
            (plain, other.saturating_add(1))
        }
    });
    other > plain
}

/// Whether the words object.
pub(crate) fn objects(text: &str) -> bool {
    if elsewhere(text) {
        // We can't read it, so anything longer than a scrap counts, as it did before.
        let letters = text.chars().filter(|c| c.is_alphabetic()).count();
        return !scrap(text) || letters > MOST_LETTERS_OF_A_SCRAP;
    }
    let words: Vec<String> = split(&text.replace('’', "'")).take(NEAR).collect();
    let mut at = 0;
    while let Some(word) = words.get(at).map(String::as_str) {
        let next = words.get(at.saturating_add(1)).map_or("", String::as_str);
        // A harmless pair is passed over whole, so that "don't stop" is not "stop".
        if HARMLESS.contains(&(word, next)) {
            at = at.saturating_add(2);
            continue;
        }
        if ALONE.contains(&word) || PAIRS.contains(&(word, next)) {
            return true;
        }
        at = at.saturating_add(1);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::objects;

    /// What the person says, and whether it is an objection.
    const TABLE: &[(&str, bool)] = &[
        ("No, wait.", true),
        ("No.", true),
        ("Nope, not that one", true),
        ("Don't draw that", true),
        ("Don't", true),
        ("don’t do that", true),
        ("Stop", true),
        ("Wait a second", true),
        ("Hang on", true),
        ("Hold on, that's wrong", true),
        ("Not that", true),
        ("Not a queue, a stream.", true),
        ("Not bad", false),
        ("Not there, over there", true),
        ("Never mind", true),
        ("Undo that please", true),
        ("Remove the cache", true),
        ("That's wrong", true),
        ("Put it somewhere else instead", true),
        ("Use Postgres instead", true),
        ("Actually, make it a queue", true),
        ("Please do not draw it", true),
        ("Um, no, I meant the other one", true),
        ("No problem", false),
        ("No worries at all", false),
        ("It's no rush", false),
        ("I don't mind", false),
        ("Don't worry about it", false),
        ("Don't stop, keep going", false),
        ("Yes", false),
        ("Sounds good, go on", false),
        ("Add a queue after it", false),
        ("Where is the blob storage", false),
        ("Mm-hm", false),
        ("Him", false),
        ("Hem", false),
        ("That is exactly right", false),
        // Too far from the start to count.
        ("I think the storage is a good idea, and then no", false),
        // Not English: anything longer than a scrap objects, as everything did before.
        ("不要画那个东西", true),
        ("请把它放到右边去", true),
        ("好", false),
        ("嗯好的", false),
    ];

    #[test]
    fn what_objects_and_what_does_not() {
        for (said, expected) in TABLE {
            assert_eq!(objects(said), *expected, "{said:?}");
        }
    }
}
