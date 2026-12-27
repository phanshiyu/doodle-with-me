//! Turns a probability of speech per chunk into "started talking" and "went quiet".

use super::Change;

/// The pause that ends talking.
const QUIET_MS: u64 = 200;
/// Chunks in a row before we say somebody is talking. One alone is often a click.
const CHUNKS_TO_START: u32 = 2;

/// The state of one stream. The thresholds depend on the network that gives the probabilities.
#[derive(Debug)]
pub(super) struct Turns {
    chunk_ms: u64,
    /// A chunk at least this likely to be speech can start talking.
    start: f32,
    /// Once talking, a chunk this likely still counts. Lower, so a soft syllable is not a pause.
    stay: f32,
    now_ms: u64,
    talking: bool,
    run: u32,
    speech_end_ms: u64,
}

impl Turns {
    pub(super) const fn new(chunk_ms: u64, start: f32, stay: f32) -> Self {
        Self {
            chunk_ms,
            start,
            stay,
            now_ms: 0,
            talking: false,
            run: 0,
            speech_end_ms: 0,
        }
    }

    pub(super) fn step(&mut self, probability: f32) -> Option<Change> {
        let start_ms = self.now_ms;
        self.now_ms = start_ms.saturating_add(self.chunk_ms);
        if self.talking {
            if probability >= self.stay {
                self.speech_end_ms = self.now_ms;
            } else if self.now_ms.saturating_sub(self.speech_end_ms) >= QUIET_MS {
                self.talking = false;
                self.run = 0;
                return Some(Change::Quiet {
                    at_ms: self.speech_end_ms,
                });
            }
            return None;
        }
        if probability < self.start {
            self.run = 0;
            return None;
        }
        self.run = self.run.saturating_add(1);
        if self.run < CHUNKS_TO_START {
            return None;
        }
        self.talking = true;
        self.speech_end_ms = self.now_ms;
        let back = u64::from(CHUNKS_TO_START - 1).saturating_mul(self.chunk_ms);
        Some(Change::Talking {
            at_ms: start_ms.saturating_sub(back),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(probabilities: &[(f32, usize)]) -> Vec<Change> {
        let mut turns = Turns::new(32, 0.5, 0.35);
        probabilities
            .iter()
            .flat_map(|&(p, n)| std::iter::repeat_n(p, n))
            .filter_map(|p| turns.step(p))
            .collect()
    }

    #[test]
    fn talking_starts_at_the_first_chunk_and_quiet_points_at_the_last() {
        assert_eq!(
            run(&[(0.0, 10), (0.9, 5), (0.0, 20)]),
            [Change::Talking { at_ms: 320 }, Change::Quiet { at_ms: 480 }]
        );
    }

    #[test]
    fn one_loud_chunk_is_not_talking() {
        assert_eq!(run(&[(0.9, 1), (0.0, 3), (0.9, 1), (0.0, 3)]), []);
    }

    #[test]
    fn a_short_pause_or_a_soft_syllable_does_not_end_talking() {
        assert_eq!(
            run(&[(0.9, 3), (0.0, 6), (0.4, 1), (0.0, 6), (0.9, 1)]),
            [Change::Talking { at_ms: 0 }]
        );
    }
}
