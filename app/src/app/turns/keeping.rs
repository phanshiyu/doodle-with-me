//! What becomes of what a stopped sentence was going to draw, and of the drawing of a `say` that
//! was cut in. Talking stops the voice, not the drawing: the drawing is held until the remark is
//! over, and then finished without a word unless the remark objected. Kept drawings are not
//! stopped or ducked by more talking; only an objection takes them back.
//!
//! `models/turns/Turns.tla` checks this: `ink`, `objected`, `Verdict` and `KeptDraws`.

use super::{Output, Sentence, Turns, objects};

impl Turns {
    /// Whether this sentence is a kept drawing that the page is finishing.
    pub(crate) fn is_kept(&self, sentence: u64) -> bool {
        self.kept.contains(&sentence)
    }

    /// Whether somebody has objected since the agent last asked for something.
    pub(crate) const fn objected(&self) -> bool {
        self.objected
    }

    /// A `say` that was cut in brings a drawing: it is held, as a stopped sentence's is, with a
    /// number of its own and no voice.
    pub(super) fn hold_drawing(&mut self) -> u64 {
        self.sentence = self.sentence.saturating_add(1);
        if self.sentences.len() >= super::MOST_SENTENCES {
            self.sentences.pop_front();
        }
        self.sentences.push_back(Sentence {
            number: self.sentence,
            text: String::new(),
            words: Vec::new(),
            played_ms: 0,
            ended: Some(super::Ended::Stopped),
        });
        self.held.push(self.sentence);
        self.cut_drawings.push(self.sentence);
        self.sentence
    }

    /// Whether a sentence with a voice was stopped and not yet settled.
    pub(super) fn voiced_held(&self) -> bool {
        self.held.iter().any(|n| !self.cut_drawings.contains(n))
    }

    /// Their words object: what was kept is taken back, and nothing held is kept until the agent
    /// asks again.
    pub(super) fn object_to(&mut self, text: &str, out: &mut Vec<Output>) {
        if !objects(text) {
            return;
        }
        self.objected = true;
        let sentences = std::mem::take(&mut self.kept);
        if !sentences.is_empty() {
            out.push(Output::Scrap { sentences });
        }
    }

    /// The held sentences are settled. Those never heard at all are named to the agent; of the
    /// others, `heard_of_you` says how far they got. Their drawings are kept, in order, unless
    /// somebody objected or `keep` is false, and then they are dropped.
    pub(super) fn settle_held(&mut self, keep: bool, out: &mut Vec<Output>) {
        let held = std::mem::take(&mut self.held);
        self.cut_drawings.clear();
        for number in held.iter().copied() {
            if let Some(sentence) = self.sentences.iter().find(|s| s.number == number)
                && sentence.heard().is_empty()
                && !sentence.text.is_empty()
            {
                let mut words = sentence.text.split_whitespace();
                let mut short: Vec<&str> = words.by_ref().take(super::MOST_NAMED_WORDS).collect();
                if words.next().is_some() {
                    short.push("…");
                }
                if self.unsaid.len() >= super::MOST_SENTENCES {
                    self.unsaid.remove(0);
                }
                self.unsaid.push(short.join(" "));
            }
        }
        if keep && !self.objected {
            for old in held {
                self.sentence = self.sentence.saturating_add(1);
                self.kept.push(self.sentence);
                out.push(Output::Kept {
                    old,
                    sentence: self.sentence,
                });
            }
            return;
        }
        // The newest first, so that each drawing goes back to what it was before.
        let dropped = held.into_iter().rev();
        out.extend(dropped.map(|sentence| Output::Dropped { sentence }));
    }
}
