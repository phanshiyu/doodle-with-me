//! The quiet after a call starts, used to make the sentences answers usually open with, one at a
//! time. A real sentence, or somebody starting to talk, stops the one being made at once.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::voice::{Cancel, OPENERS, Speaker};

/// Shared between the threads that can interrupt and the voice thread.
#[derive(Debug, Default)]
pub(super) struct Warm {
    cancel: Cancel,
    /// Numbers of its own for what it makes, so stopping one stops nothing else.
    latest: AtomicU64,
    talking: AtomicBool,
}

impl Warm {
    /// Somebody else needs the voice, or the computer, now.
    pub(super) fn give_way(&self) {
        self.cancel.through(self.latest.load(Ordering::SeqCst));
    }

    pub(super) fn talking(&self, now: bool) {
        self.talking.store(now, Ordering::SeqCst);
        if now {
            self.give_way();
        }
    }

    pub(super) fn is_talking(&self) -> bool {
        self.talking.load(Ordering::SeqCst)
    }

    /// The number the next one gets. Taken before looking for a real sentence, so that one which
    /// arrives after the look stops it.
    pub(super) fn number(&self) -> u64 {
        self.latest.fetch_add(1, Ordering::SeqCst).saturating_add(1)
    }
}

/// The openers still to be made.
#[derive(Debug)]
pub(super) struct Openers {
    made: usize,
}

impl Openers {
    /// None for a voice that would not keep them.
    pub(super) fn of(voice: &dyn Speaker) -> Self {
        Self {
            made: if voice.remembers() { 0 } else { OPENERS.len() },
        }
    }

    pub(super) const fn left(&self) -> bool {
        self.made < OPENERS.len()
    }

    /// Makes the next one under `number`. One that was stopped is made again later.
    pub(super) fn make(&mut self, voice: &mut dyn Speaker, number: u64, warm: &Warm) {
        let Some(opener) = OPENERS.get(self.made) else {
            return;
        };
        let made = voice.say(number, opener, &warm.cancel, &mut |_| {});
        if made.is_err() {
            tracing::warn!("an opening could not be made ahead");
        }
        if made.is_err() || !warm.cancel.is_cancelled(number) {
            self.made = self.made.saturating_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::voice::fake::FakeSpeaker;

    #[test]
    fn what_gives_way_is_made_again_and_nothing_else_is_stopped() {
        let warm = Warm::default();
        let first = warm.number();
        warm.give_way();
        let second = warm.number();
        assert!(warm.cancel.is_cancelled(first) && !warm.cancel.is_cancelled(second));
        let mut voice = FakeSpeaker {
            per_word: Duration::ZERO,
        };
        let mut openers = Openers { made: 0 };
        openers.make(&mut voice, first, &warm);
        assert_eq!(openers.made, 0);
        openers.make(&mut voice, second, &warm);
        assert_eq!(openers.made, 1);
        assert!(!Openers::of(&voice).left());
    }
}
