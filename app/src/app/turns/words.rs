//! What a few words tell us: whether they are only listening noises, and whether a sentence could
//! end on them.

/// How much the person said. In order: nothing, only listening noises, real words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Words {
    #[default]
    None,
    Nod,
    Real,
}

/// Sounds that mean "I'm listening" and nothing more.
const NODS: &[&str] = &[
    "m", "mm", "mmm", "hm", "hmm", "mhm", "mhmm", "mmhm", "mm-hm", "mm-hmm", "uh-huh", "uh", "um",
    "yeah", "yep", "yes", "right", "okay", "ok", "嗯",
];
/// The listening noises that also answer a yes-or-no question.
const YESES: &[&str] = &["yeah", "yep", "yes", "right", "okay", "ok"];
/// The same, when they come as two words.
const NOD_PAIRS: &[(&str, &str)] = &[("i", "see"), ("uh", "huh")];
/// Words a sentence doesn't end on.
const DANGLING: &[&str] = &[
    "and", "but", "or", "the", "a", "an", "because", "of", "with", "if", "my", "your", "their",
    "our", "um", "uh",
];

pub(super) fn split(text: &str) -> impl Iterator<Item = String> + '_ {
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

/// Listening noises with a yes among them.
pub(crate) fn says_yes(text: &str) -> bool {
    classify(text) == Words::Nod && split(text).any(|word| YESES.contains(&word.as_str()))
}

pub(crate) fn dangling(text: &str) -> bool {
    split(text)
        .last()
        .is_some_and(|word| DANGLING.contains(&word.as_str()))
}

/// Words a doubtful remark has at most. Longer ones are somebody really talking.
const SCRAP_WORDS: usize = 3;

/// The first word that is more than a listening noise, for comparing one reading with the next.
pub(crate) fn first_real(text: &str) -> Option<String> {
    split(text).find(|word| !NODS.contains(&word.as_str()))
}

/// Few enough words that, unsure, they may be nothing at all.
pub(crate) fn scrap(text: &str) -> bool {
    split(text).count() <= SCRAP_WORDS
}

/// Whether the words end the way a finished sentence is written. A word or two is not enough:
/// "No." is often followed by what they want instead.
pub(crate) fn ends_sentence(text: &str) -> bool {
    split(text).count() > 2
        && text.trim_end().ends_with(['.', '?', '!', '。', '？', '！'])
        && !dangling(text)
}
