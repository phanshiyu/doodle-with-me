//! Joining the sound of one decoding to the next. Each decoding makes the whole sentence so far
//! again, and its end is not to be trusted yet, so the last part is held back and the next one is
//! faded in where the last one stopped.

/// Kept back from a decoding that more tokens will follow.
const HOLD: usize = 4_800;
/// The length of the fade, 20 ms.
const FADE: usize = 480;

#[derive(Debug, Default)]
pub(super) struct Joiner {
    /// Samples handed on.
    sent: usize,
    /// What the last decoding made of the samples after those.
    next: Vec<f32>,
}

impl Joiner {
    /// The new samples in `sound`, a decoding of everything so far. `last` when nothing follows.
    pub(super) fn take(&mut self, sound: &[f32], last: bool) -> Vec<f32> {
        let end = if last {
            sound.len()
        } else {
            sound.len().saturating_sub(HOLD).max(self.sent)
        };
        let mut new: Vec<f32> = sound.iter().take(end).skip(self.sent).copied().collect();
        let width = f32::from(u16::try_from(FADE).unwrap_or(u16::MAX));
        for ((value, before), at) in new.iter_mut().zip(&self.next).zip(0_u16..) {
            let share = f32::from(at) / width;
            *value = (*value - before).mul_add(share, *before);
        }
        // A decoding that came out shorter than what was handed on adds nothing.
        self.sent = self.sent.max(end);
        self.next = sound.iter().skip(self.sent).take(FADE).copied().collect();
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_is_held_back_and_faded_into_the_next_decoding() {
        let mut joiner = Joiner::default();
        let first = joiner.take(&vec![1.0; 10_000], false);
        assert_eq!(first.len(), 10_000 - HOLD);
        let second = joiner.take(&vec![0.0; 20_000], true);
        assert_eq!(first.len() + second.len(), 20_000);
        assert!(second.first().is_some_and(|v| (v - 1.0).abs() < 1e-6));
        assert!(second.get(FADE).is_some_and(|v| v.abs() < 1e-6));
    }

    #[test]
    fn a_shorter_decoding_adds_nothing() {
        let mut joiner = Joiner::default();
        joiner.take(&vec![1.0; 10_000], false);
        assert_eq!(joiner.take(&[0.0; 100], true), Vec::<f32>::new());
    }
}
