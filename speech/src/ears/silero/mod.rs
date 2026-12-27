//! Silero v6 behind the [`Ear`] interface. It reads 8 kHz, so the sound is halved first.

mod network;

use network::Silero;

use super::turns::Turns;
use super::{Change, Ear};
use crate::sound::Halver;

/// The time one reading of the network covers.
const CHUNK_MS: u64 = 32;
const START: f32 = 0.5;
const STAY: f32 = 0.35;

#[derive(Debug)]
pub(super) struct SileroEar {
    halver: Halver,
    network: Silero,
    turns: Turns,
}

impl SileroEar {
    pub(super) fn new() -> Self {
        Self {
            halver: Halver::new(),
            network: Silero::new(),
            turns: Turns::new(CHUNK_MS, START, STAY),
        }
    }
}

impl Ear for SileroEar {
    fn hear(&mut self, samples: &[i16]) -> Vec<Change> {
        let probabilities = self.network.push(&self.halver.push(samples));
        probabilities
            .into_iter()
            .filter_map(|probability| self.turns.step(probability))
            .collect()
    }
}
