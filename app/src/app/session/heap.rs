//! Telling the agent that the person piled things on each other.

use crate::app::turns::Input;

use super::{Outside, Session};

/// How long the person is quiet after piling things up before the agent is told.
const QUIET_MS: u64 = 3_000;

#[derive(Debug, Default)]
pub(super) struct Heap {
    /// When they last changed something on the board.
    moved_at: Option<u64>,
    /// The names of what they piled up, to be told once.
    ready: Vec<String>,
}

impl Heap {
    /// They changed something: what was ready is out of date.
    pub(super) fn moved(&mut self, now_ms: u64) {
        self.moved_at = Some(now_ms);
        self.ready.clear();
    }

    /// What is ready to tell, once.
    pub(super) fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.ready)
    }
}

impl<O: Outside> Session<O> {
    /// A while after the person stopped changing the board, with three things or more on each
    /// other, a `listen` that waits is ended with that, and the next answer carries it.
    pub(super) fn heap_tick(&mut self) {
        let now = self.now_ms();
        let Some(live) = &mut self.live else { return };
        let Some(at) = live.heap.moved_at else { return };
        if now.saturating_sub(at) < QUIET_MS {
            return;
        }
        live.heap.moved_at = None;
        let names = self.scene.heap();
        if names.is_empty() {
            return;
        }
        if let Some(live) = &mut self.live {
            live.heap.ready = names;
        }
        self.turn(Input::EndListen);
    }
}
