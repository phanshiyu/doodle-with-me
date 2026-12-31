//! A `say` that was written before the agent could read the words that just went out.
//!
//! An agent that sends several calls in one go has written all of them before the first answer
//! comes back. When the first `say` returns the person's words, the second was written without
//! them. Queuing it would count as an answer, clear what is owed and leave the person ignored.
//! So a `say` that arrives within `READ_MS` of the words going out gets a cut-in without them,
//! and answers nothing.
//!
//! `models/turns/Turns.tla` checks this: `sent`, `EarlySay` and `EarlySayAnswersNothing`.

use super::Turns;

/// The fastest real answer to words seen on a call took 1.3 s, so a `say` that comes sooner than
/// this after them was written before the agent could have read them.
pub(super) const READ_MS: u64 = 800;

impl Turns {
    /// The words of the person went out with a `say` or a `look`, at this time.
    pub(super) const fn handed_at(&mut self, now_ms: u64) {
        self.handed_ms = Some(now_ms);
    }

    /// Whether a `say` that reached us at `since_ms` was written before the words that went out
    /// could be read.
    pub(super) fn unread(&self, since_ms: u64) -> bool {
        self.handed_ms
            .is_some_and(|handed| since_ms < handed.saturating_add(READ_MS))
    }
}
