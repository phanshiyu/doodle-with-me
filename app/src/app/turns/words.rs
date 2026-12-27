//! What a few words tell us: whether they are only listening noises, and whether a sentence could
//! end on them.

/// How much the person said. In order: nothing, only listening noises, real words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Words {
    None,
    Nod,
    Real,
}

/// Sounds that mean "I'm listening" and nothing more.
const NODS: &[&str] = &[
    "m", "mm", "mmm", "hm", "hmm", "mhm", "mhmm", "mmhm", "mm-hm", "mm-hmm", "uh-huh", "uh", "um",
    "yeah", "yep", "yes", "right", "okay", "ok", "嗯",
];
/// The same, when they come as two words.
const NOD_PAIRS: &[(&str, &str)] = &[("i", "see"), ("uh", "huh")];
/// Words a sentence doesn't end on.
const DANGLING: &[&str] = &[
    "and", "but", "or", "the", "a", "an", "because", "of", "with", "if", "my", "your", "their",
    "our", "um", "uh",
];

fn split(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '\''))
        .map(|word| word.trim_matches('-').to_lowercase())
        .filter(|word| !word.is_empty())
}

pub(crate) fn classify(text: &str) -> Words {
    let mut words = split(text).peekable();
    if words.peek().is_none() {
        return Words::None;
    }
    while let Some(word) = words.next() {
        let paired = NOD_PAIRS
            .iter()
            .any(|(first, second)| word == *first && words.peek().is_some_and(|w| w == second));
        if paired {
            words.next();
        } else if !NODS.contains(&word.as_str()) {
            return Words::Real;
        }
    }
    Words::Nod
}

pub(crate) fn dangling(text: &str) -> bool {
    split(text)
        .last()
        .is_some_and(|word| DANGLING.contains(&word.as_str()))
}
