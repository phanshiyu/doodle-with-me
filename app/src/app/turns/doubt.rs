//! Words that wait for the agent but that speech wasn't sure of, a few of them, and that don't
//! object. They are no reason to refuse the agent's sentence: it is queued as usual, and the
//! words stay waiting for the next `listen`. Sure words, words that object and somebody talking
//! right now still make a `say` come back as a cut-in.
//!
//! `models/turns/Turns.tla` checks this: `doubted` and `NoSayPastSureWords`.

use super::{Turns, objects};

impl Turns {
    /// Whether everything that waits is a few unsure words that don't object, and the agent
    /// hasn't been stopped: nothing in it needs an answer before a sentence goes out.
    pub(super) fn only_doubt_waits(&self) -> bool {
        !self.waiting.is_empty()
            && !self.cut
            && self.waiting.iter().all(|w| w.doubtful && !objects(&w.text))
    }
}
