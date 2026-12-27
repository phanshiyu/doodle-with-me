//! Cancelling, from another thread, including a model run that is under way.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Which sentences are cancelled, and how to stop the one being made.
#[derive(Default)]
pub(crate) struct Cancel {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// This sentence and every one before it is cancelled.
    through: Option<u64>,
    running: Option<(u64, Box<dyn Fn() + Send>)>,
}

impl std::fmt::Debug for Cancel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cancel").finish_non_exhaustive()
    }
}

impl Cancel {
    /// Cancels `sentence` and every one before it.
    pub(crate) fn through(&self, sentence: u64) {
        let mut state = self.lock();
        state.through = state.through.max(Some(sentence));
        if let Some((running, stop)) = &state.running
            && *running <= sentence
        {
            stop();
        }
    }

    pub(crate) fn is_cancelled(&self, sentence: u64) -> bool {
        Some(sentence) <= self.lock().through
    }

    /// Says that work on `sentence` starts and how to stop it. `false` when it is cancelled.
    pub(crate) fn begin(&self, sentence: u64, stop: Box<dyn Fn() + Send>) -> bool {
        let mut state = self.lock();
        let wanted = Some(sentence) > state.through;
        if wanted {
            state.running = Some((sentence, stop));
        }
        drop(state);
        wanted
    }

    pub(crate) fn end(&self) {
        self.lock().running = None;
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Both fields are whole after every write, so a poisoned lock is still good.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    #[test]
    fn cancelling_covers_everything_before_and_never_goes_back() {
        let cancel = Cancel::default();
        assert!(!cancel.is_cancelled(0));
        cancel.through(5);
        cancel.through(2);
        assert!(cancel.is_cancelled(0) && cancel.is_cancelled(5));
        assert!(!cancel.is_cancelled(6));
    }

    #[test]
    fn the_work_under_way_is_stopped_only_if_it_is_cancelled() {
        let cancel = Cancel::default();
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stopped);
        assert!(cancel.begin(3, Box::new(move || flag.store(true, Ordering::SeqCst))));
        cancel.through(2);
        assert!(!stopped.load(Ordering::SeqCst));
        cancel.through(3);
        assert!(stopped.load(Ordering::SeqCst));
        assert!(!cancel.begin(3, Box::new(|| {})));
    }
}
