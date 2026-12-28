//! `NeMo`'s log-mel features, which every Parakeet model reads.
//!
//! The same steps as `NeMo`'s `FilterbankFeatures`, with the settings in the models' own
//! `model_config.yaml`: pre-emphasis 0.97 over the whole sound, 256 zeros on each side, then every
//! 10 ms a 512-point frame with a 25 ms symmetric Hann window in its middle; power spectrum; mel
//! filters as `librosa` makes them (Slaney's scale and area normalisation, 0 to 8000 Hz);
//! `ln(x + 2^-24)`; and each mel bin scaled to mean 0 and deviation 1 over the sound.

use std::f32::consts::PI;

use super::super::fft::{FFT_LEN, Fft};

/// Samples in one window: 25 ms at 16 kHz.
const WINDOW: usize = 400;
/// Samples between frames: 10 ms.
const HOP: usize = 160;
/// Where the window starts inside the FFT.
const WINDOW_AT: usize = (FFT_LEN - WINDOW) / 2;
const PRE_EMPHASIS: f32 = 0.97;
/// Added before the log, so silence has one.
const LOG_GUARD: f32 = 1.0 / 16_777_216.0;
/// Added to the deviation, so a bin that never changes divides by something.
const DEVIATION_GUARD: f32 = 1e-5;
/// Bins of the power spectrum, the last one at 8000 Hz.
const SPECTRUM: usize = FFT_LEN / 2 + 1;

/// One triangular mel filter: the first spectrum bin it covers and a weight per bin from there.
#[derive(Debug)]
struct Filter {
    first: usize,
    weights: Vec<f32>,
}

/// The fixed tables.
#[derive(Debug)]
pub(super) struct Features {
    window: Vec<f32>,
    filters: Vec<Filter>,
    fft: Fft,
}

impl Features {
    pub(super) fn new(bins: usize) -> Self {
        Self {
            window: hann(),
            filters: mel_filters(bins),
            fft: Fft::new(),
        }
    }

    /// The features of 16 kHz mono sound in `-1.0..=1.0`, one row per mel bin and one column per
    /// frame, and the number of frames: one for every whole 10 ms.
    pub(super) fn of(&self, samples: &[f32]) -> (Vec<f32>, usize) {
        let frames = samples.len() / HOP;
        let mut padded = vec![0.0_f32; FFT_LEN / 2];
        let mut previous = 0.0;
        padded.extend(samples.iter().map(|&sample| {
            let value = PRE_EMPHASIS.mul_add(-previous, sample);
            previous = sample;
            value
        }));
        padded.resize(padded.len().saturating_add(FFT_LEN / 2), 0.0);

        let bins = self.filters.len();
        let mut out = vec![0.0_f32; bins.saturating_mul(frames)];
        let mut frame = vec![0.0_f32; FFT_LEN];
        let mut re = vec![0.0_f32; FFT_LEN];
        let mut im = vec![0.0_f32; FFT_LEN];
        for index in 0..frames {
            let start = index.saturating_mul(HOP).saturating_add(WINDOW_AT);
            frame.fill(0.0);
            for ((slot, sample), weight) in frame
                .iter_mut()
                .skip(WINDOW_AT)
                .zip(padded.iter().skip(start))
                .zip(&self.window)
            {
                *slot = sample * weight;
            }
            self.fft.power(&frame, &mut re, &mut im);
            for (row, filter) in out.chunks_exact_mut(frames).zip(&self.filters) {
                let energy: f32 = filter
                    .weights
                    .iter()
                    .zip(re.iter().skip(filter.first))
                    .map(|(weight, power)| weight * power)
                    .sum();
                if let Some(slot) = row.get_mut(index) {
                    *slot = (energy + LOG_GUARD).ln();
                }
            }
        }
        if frames > 0 {
            for row in out.chunks_exact_mut(frames) {
                normalise(row);
            }
        }
        (out, frames)
    }
}

/// Mean 0 and deviation 1, the deviation over one less than the count, as `NeMo` takes it.
fn normalise(row: &mut [f32]) {
    let count = float_of(row.len());
    let mean = row.iter().sum::<f32>() / count;
    let squares: f32 = row.iter().map(|value| (value - mean).powi(2)).sum();
    let deviation = (squares / (count - 1.0).max(1.0)).sqrt() + DEVIATION_GUARD;
    for value in row {
        *value = (*value - mean) / deviation;
    }
}

fn hann() -> Vec<f32> {
    (0..WINDOW)
        .map(|n| {
            let angle = 2.0 * PI * float_of(n) / float_of(WINDOW.saturating_sub(1));
            0.5_f32.mul_add(-angle.cos(), 0.5)
        })
        .collect()
}

/// Slaney's mel scale: straight up to 1000 Hz, logarithmic above.
const HZ_PER_MEL: f32 = 200.0 / 3.0;
const BREAK_HZ: f32 = 1_000.0;
const BREAK_MEL: f32 = 15.0;

fn log_step() -> f32 {
    6.4_f32.ln() / 27.0
}

fn mel(hz: f32) -> f32 {
    if hz < BREAK_HZ {
        hz / HZ_PER_MEL
    } else {
        BREAK_MEL + (hz / BREAK_HZ).ln() / log_step()
    }
}

fn hertz(mel: f32) -> f32 {
    if mel < BREAK_MEL {
        mel * HZ_PER_MEL
    } else {
        BREAK_HZ * ((mel - BREAK_MEL) * log_step()).exp()
    }
}

/// `bins` triangles between 0 and 8000 Hz, each scaled to the same area.
fn mel_filters(bins: usize) -> Vec<Filter> {
    let top = mel(8_000.0);
    let edge = |n: usize| hertz(top * float_of(n) / float_of(bins.saturating_add(1)));
    (0..bins)
        .map(|bin| {
            let (left, center, right) = (
                edge(bin),
                edge(bin.saturating_add(1)),
                edge(bin.saturating_add(2)),
            );
            let area = 2.0 / (right - left);
            let weights: Vec<(usize, f32)> = (0..SPECTRUM)
                .filter_map(|index| {
                    let hz = float_of(index) * 16_000.0 / float_of(FFT_LEN);
                    let rise = (hz - left) / (center - left);
                    let fall = (right - hz) / (right - center);
                    let weight = rise.min(fall);
                    (weight > 0.0).then_some((index, weight * area))
                })
                .collect();
            let first = weights.first().map_or(0, |(index, _)| *index);
            Filter {
                first,
                weights: weights.into_iter().map(|(_, weight)| weight).collect(),
            }
        })
        .collect()
}

/// A count or index as a float. Forty seconds of sound has 4000 frames, so nothing here passes
/// what a `u16` holds.
fn float_of(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::super::super::sensevoice::test_signal;
    use super::super::frontend_vectors::{FRAMES, WITH_80, WITH_128};
    use super::*;

    fn matches_nemo<const BINS: usize>(reference: &[[f32; BINS]; 3]) {
        let (features, frames) = Features::new(BINS).of(&test_signal(1_600));
        assert_eq!(frames, 10);
        for (&frame, expected) in FRAMES.iter().zip(reference) {
            for (bin, (row, want)) in features.chunks_exact(frames).zip(expected).enumerate() {
                let got = row.get(frame).copied().unwrap_or(f32::NAN);
                assert!(
                    (got - want).abs() <= 0.02,
                    "frame {frame} bin {bin}: {got} against {want}"
                );
            }
        }
    }

    #[test]
    fn the_features_are_the_ones_nemo_makes() {
        matches_nemo(&WITH_80);
        matches_nemo(&WITH_128);
    }

    #[test]
    fn there_is_a_frame_for_every_whole_ten_milliseconds() {
        let features = Features::new(80);
        for (samples, frames) in [(0, 0), (159, 0), (160, 1), (16_000, 100)] {
            assert_eq!(features.of(&vec![0.1; samples]).1, frames);
        }
    }

    #[test]
    fn silence_gives_numbers() {
        let (features, _) = Features::new(80).of(&[0.0; 1_600]);
        assert!(features.iter().all(|value| value.is_finite()));
    }
}
