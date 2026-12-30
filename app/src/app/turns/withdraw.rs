//! Taking back a sentence that was queued and is then refused, so that it ends as a refusal
//! at arrival does: not said, not drawn, and the agent told. The turn machine forgets it as if
//! it had never been queued.

use super::{Mumble, Owed, Turns, Waits};

/// What queuing a sentence changed besides the sentence.
#[derive(Debug)]
pub(super) struct Before {
    sentence: u64,
    owed: Option<Owed>,
    waits: Waits,
    mumble: Mumble,
    objected: bool,
}

impl Turns {
    /// Notes what is about to change because sentence number `sentence` is queued.
    pub(super) fn remember_before(&mut self, sentence: u64) {
        self.before_queue = Some(Before {
            sentence,
            owed: self.owed.clone(),
            waits: self.waits,
            mumble: self.mumble,
            objected: self.objected,
        });
    }

    /// The sentence is gone, and what its queuing changed is as it was.
    pub(super) fn withdraw(&mut self, sentence: u64) {
        self.sentences.retain(|s| s.number != sentence);
        if let Some(before) = self.before_queue.take_if(|b| b.sentence == sentence) {
            self.owed = before.owed;
            self.waits = before.waits;
            self.mumble = before.mumble;
            self.objected = before.objected;
        }
    }
}
