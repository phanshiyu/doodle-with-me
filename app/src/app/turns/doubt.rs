//! Words that wait for the agent but that speech wasn't sure of, a few of them, and that don't
//! object. They are no reason to refuse the agent's sentence: it is queued as usual, and the
//! words stay waiting for the next `listen`. Sure words, words that object and somebody talking
//! right now still make a `say` come back as a cut-in.
//!
//! When such words stop the agent, what they stopped is said again, as after a cough. Its drawing
//! doesn't wait for that: it is finished at once, without a word, so that one mumble after another
//! can't keep it off the board.
//!
//! `models/turns/Turns.tla` checks this: `doubted` and `NoSayPastSureWords`.

use super::{Output, Turns, objects};

impl Turns {
    /// Whether everything that waits is a few unsure words that don't object, and the agent
    /// hasn't been stopped: nothing in it needs an answer before a sentence goes out.
    pub(super) fn only_doubt_waits(&self) -> bool {
        !self.waiting.is_empty() && !self.cut && self.nothing_sure_waits()
    }

    /// Whether nothing waits but such words, if anything does.
    pub(super) fn nothing_sure_waits(&self) -> bool {
        self.waiting.iter().all(|w| w.doubtful && !objects(&w.text))
    }

    /// Whether such words may leave the agent to go on: they stopped a voice, and nobody has
    /// said anything surer or objected.
    pub(super) fn may_go_on(&self) -> bool {
        self.voiced_held() && !self.objected && self.nothing_sure_waits()
    }

    /// What was stopped goes on: each drawing now, by itself, and then the voice from the start
    /// of each sentence.
    pub(super) fn go_on(&mut self, out: &mut Vec<Output>) {
        self.cut = false;
        for old in self.held.clone() {
            self.sentence = self.sentence.saturating_add(1);
            self.kept.push(self.sentence);
            out.push(Output::Kept {
                old,
                sentence: self.sentence,
            });
        }
        // What had no voice is only a drawing, and that is on its way.
        let voiced: Vec<u64> = self
            .sentences
            .iter()
            .filter(|s| !s.text.is_empty())
            .map(|s| s.number)
            .collect();
        self.held.retain(|number| voiced.contains(number));
        self.cut_drawings.clear();
        self.say_again(out);
    }
}
