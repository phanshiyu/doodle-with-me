//! An adapter for tests: anything loud is speech.

use super::turns::Turns;
use super::{Change, Ear};

/// 10 ms of 16 kHz sound.
const CHUNK: usize = 160;

#[derive(Debug)]
pub(crate) struct FakeEar {
    turns: Turns,
    pending: Vec<i16>,
}

impl FakeEar {
    pub(crate) const fn new() -> Self {
        Self {
            turns: Turns::new(10, 0.5, 0.5),
            pending: Vec::new(),
        }
    }
}

impl Ear for FakeEar {
    fn hear(&mut self, samples: &[i16]) -> Vec<Change> {
        self.pending.extend_from_slice(samples);
        let (chunks, rest) = self.pending.as_chunks::<CHUNK>();
        let changes = chunks
            .iter()
            .filter_map(|chunk| {
                let loud = chunk.iter().any(|s| s.unsigned_abs() > 1_000);
                self.turns.step(f32::from(u8::from(loud)))
            })
            .collect();
        self.pending = rest.to_vec();
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fake_passes_the_suite() {
        super::super::suite::check(&|| Box::new(FakeEar::new()), &vec![5_000; 16_000]);
    }
}
