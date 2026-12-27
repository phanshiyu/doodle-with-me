//! Sample rates and levels.

/// Halves the sample rate of a stream, from 16 kHz to 8 kHz.
#[derive(Debug)]
pub(crate) struct Halver {
    /// A windowed-sinc low-pass that removes what 8 kHz cannot hold.
    taps: [f32; TAPS],
    /// The end of the sound already seen.
    history: Vec<i16>,
    /// The next output needs one more sample of input first.
    odd: bool,
}

const TAPS: usize = 31;

impl Halver {
    pub(crate) fn new() -> Self {
        let mut taps = [0.0_f32; TAPS];
        let mut index = 0_u16;
        for tap in &mut taps {
            let offset = f32::from(index) - 15.0;
            // Cut-off at 3.8 kHz of 16 kHz.
            let angle = std::f32::consts::TAU * 3_800.0 / 16_000.0 * offset;
            let sinc = if offset == 0.0 {
                1.0
            } else {
                angle.sin() / angle
            };
            let window = 0.46_f32.mul_add(
                -(std::f32::consts::TAU * f32::from(index) / 30.0).cos(),
                0.54,
            );
            *tap = sinc * window;
            index = index.saturating_add(1);
        }
        let sum: f32 = taps.iter().sum();
        for tap in &mut taps {
            *tap /= sum;
        }
        Self {
            taps,
            history: vec![0; TAPS - 1],
            odd: false,
        }
    }

    /// One output sample for every two input samples, however the input is cut up.
    pub(crate) fn push(&mut self, samples: &[i16]) -> Vec<i16> {
        let mut joined = std::mem::take(&mut self.history);
        joined.extend_from_slice(samples);
        let mut out = Vec::with_capacity(samples.len() / 2);
        for window in joined.windows(TAPS) {
            if !self.odd {
                let value = window
                    .iter()
                    .zip(&self.taps)
                    .map(|(sample, tap)| f32::from(*sample) * tap)
                    .sum();
                out.push(to_i16(value));
            }
            self.odd = !self.odd;
        }
        self.history = joined.split_off(joined.len().saturating_sub(TAPS - 1));
        out
    }
}

/// The nearest 16-bit sample, clipped to the range.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is rounded and clamped into i16 first, and std has no checked float conversion"
)]
pub(crate) fn to_i16(value: f32) -> i16 {
    value
        .round()
        .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// Model output in `-1.0..=1.0` as 16-bit sound.
pub(crate) fn from_float(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|sample| to_i16(sample * 32_767.0))
        .collect()
}

/// 16-bit sound as `-1.0..1.0`.
pub(crate) fn to_float(samples: &[i16]) -> Vec<f32> {
    samples
        .iter()
        .map(|sample| f32::from(*sample) / 32_768.0)
        .collect()
}

/// The first sample that can be heard and the one after the last. `None` in silence.
pub(crate) fn audible(samples: &[i16]) -> Option<(usize, usize)> {
    const FLOOR: u16 = 330;
    let loud = |sample: &i16| sample.unsigned_abs() > FLOOR;
    let first = samples.iter().position(loud)?;
    let last = samples.iter().rposition(loud)?;
    Some((first, last.saturating_add(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, length: u16) -> Vec<i16> {
        (0..length)
            .map(|n| {
                to_i16((std::f32::consts::TAU * hz * f32::from(n) / 16_000.0).sin() * 10_000.0)
            })
            .collect()
    }

    fn peak(samples: &[i16]) -> u16 {
        samples
            .iter()
            .skip(40)
            .map(|s| s.unsigned_abs())
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn halving_keeps_speech_and_removes_what_would_fold_back() {
        let low = Halver::new().push(&tone(500.0, 3_200));
        assert_eq!(low.len(), 1_600);
        assert!(peak(&low) > 9_500);
        assert!(peak(&Halver::new().push(&tone(6_000.0, 3_200))) < 500);
    }

    #[test]
    fn the_size_of_the_pieces_does_not_matter() {
        let input = tone(700.0, 2_001);
        let whole = Halver::new().push(&input);
        for size in [1, 3, 320, 511] {
            let mut halver = Halver::new();
            let pieces: Vec<i16> = input.chunks(size).flat_map(|p| halver.push(p)).collect();
            assert_eq!(pieces, whole, "pieces of {size}");
        }
    }

    #[test]
    fn audible_finds_the_sound_between_the_silences() {
        assert_eq!(audible(&[0, 10, 900, 0, -900, 5]), Some((2, 5)));
        assert_eq!(audible(&[0, 100, -100]), None);
    }

    #[test]
    fn samples_clip_instead_of_wrapping() {
        assert_eq!(from_float(&[2.0, -2.0, 0.0]), [i16::MAX, i16::MIN, 0]);
    }
}
