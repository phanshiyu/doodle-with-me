//! The `SenseVoice` front end: audio in, the 560-number feature rows the ONNX model reads out.
//!
//! Three steps, each written to match what the model was trained on:
//!
//! 1. **Fbank.** Kaldi-style 80-bin log-mel filterbank. The settings are the ones sherpa-onnx sets for
//!    `SenseVoice` (`offline-recognizer-sense-voice-impl.h`, which calls kaldi-native-fbank): 16 kHz,
//!    25 ms Hamming window, 10 ms hop, `snip_edges = true`, no dither, DC offset removed, 0.97
//!    pre-emphasis, 512-point FFT, power spectrum, 20 Hz to 8000 Hz (`high_freq = 0`, which Kaldi reads as the Nyquist frequency), natural
//!    log. The model's metadata says `normalize_samples = 0`, so samples are scaled to the 16-bit
//!    range (times 32768) before anything else.
//! 2. **LFR.** Low frame rate stacking, as `FunASR`'s `apply_lfr` does it: 7 frames per output row, 6
//!    frames apart, 3 copies of the first frame added in front and the last frame repeated at the
//!    end when the last window runs short, so there are `ceil(frames / 6)` rows.
//! 3. **CMVN.** `(x + neg_mean) * inv_stddev` per column, with the two vectors stored in the ONNX
//!    file's metadata.
//!
//! The window code and filter bank are built once; a call allocates only its output and two small
//! scratch buffers.

use std::f32::consts::PI;

/// Samples in one analysis window: 25 ms at 16 kHz.
const WINDOW: usize = 400;
/// Samples between windows: 10 ms.
const HOP: usize = 160;
/// FFT length: the next power of two above the window.
const FFT_LEN: usize = 512;
/// Power-spectrum bins the filters read (`FFT_LEN / 2`, without the Nyquist bin, as Kaldi does).
const SPECTRUM: usize = FFT_LEN / 2;
/// Mel filters per frame.
pub(super) const MEL_BINS: usize = 80;
/// Frames stacked into one model row.
pub(super) const LFR_WINDOW: usize = 7;
/// Frames between stacked rows.
pub(super) const LFR_SHIFT: usize = 6;
/// Columns in one model row.
pub(super) const ROW_LEN: usize = MEL_BINS * LFR_WINDOW;
/// Frames of padding in front: `(LFR_WINDOW - 1) / 2`.
const LFR_LEFT_PAD: usize = 3;

const SAMPLE_RATE: f32 = 16_000.0;
const LOW_HZ: f32 = 20.0;
/// The Nyquist frequency, which is what `high_freq = 0` means.
const HIGH_HZ: f32 = 8_000.0;
const PRE_EMPHASIS: f32 = 0.97;
/// The model expects 16-bit sample values.
const PCM_SCALE: f32 = 32_768.0;

/// One triangular mel filter: the first spectrum bin it covers and a weight per bin from there.
#[derive(Debug)]
struct Filter {
    first: usize,
    weights: Vec<f32>,
}

/// The fixed tables of the filterbank.
#[derive(Debug)]
pub(super) struct Fbank {
    window: Vec<f32>,
    filters: Vec<Filter>,
    /// For each FFT input position, the sample it takes (bit-reversed order).
    order: Vec<usize>,
    /// `exp(-2 pi i k / FFT_LEN)` for `k < FFT_LEN / 2`, as (cos, sin) pairs.
    twiddles: Vec<(f32, f32)>,
}

impl Fbank {
    pub(super) fn new() -> Self {
        Self {
            window: hamming(),
            filters: mel_filters(),
            order: bit_reversal(),
            twiddles: twiddles(),
        }
    }

    /// Log-mel features of 16 kHz mono samples in `-1.0..=1.0`: `MEL_BINS` numbers per frame,
    /// frame after frame. With `snip_edges = true` a frame needs a whole window, so there are
    /// `1 + (samples - 400) / 160` frames, and none for a clip under 25 ms.
    pub(super) fn features(&self, samples: &[f32]) -> Vec<f32> {
        let frames = samples
            .len()
            .checked_sub(WINDOW)
            .and_then(|spare| spare.checked_div(HOP))
            .map_or(0, |whole| whole.saturating_add(1));
        let mut out = Vec::with_capacity(frames.saturating_mul(MEL_BINS));
        let mut frame = vec![0.0_f32; WINDOW];
        let mut re = vec![0.0_f32; FFT_LEN];
        let mut im = vec![0.0_f32; FFT_LEN];
        for index in 0..frames {
            self.load_frame(samples, index, &mut frame);
            self.spectrum(&frame, &mut re, &mut im);
            for filter in &self.filters {
                let energy: f32 = filter
                    .weights
                    .iter()
                    .zip(re.iter().skip(filter.first))
                    .map(|(weight, power)| weight * power)
                    .sum();
                out.push(energy.max(f32::EPSILON).ln());
            }
        }
        out
    }

    /// Copies one window out of `samples`, scaled, with the DC offset removed, pre-emphasised and
    /// windowed. Window `index` starts at sample `index * HOP`.
    fn load_frame(&self, samples: &[f32], index: usize, frame: &mut [f32]) {
        let start = index.saturating_mul(HOP);
        let window = samples.iter().skip(start);
        for (slot, sample) in frame.iter_mut().zip(window) {
            *slot = sample * PCM_SCALE;
        }
        let mean = frame.iter().sum::<f32>() / float_of(frame.len().max(1));
        for slot in frame.iter_mut() {
            *slot -= mean;
        }
        let first = frame.first().copied().unwrap_or(0.0);
        let mut previous = first;
        for (slot, weight) in frame.iter_mut().zip(&self.window).skip(1) {
            let current = *slot;
            *slot = PRE_EMPHASIS.mul_add(-previous, current) * weight;
            previous = current;
        }
        if let (Some(slot), Some(weight)) = (frame.first_mut(), self.window.first()) {
            *slot = first * (1.0 - PRE_EMPHASIS) * weight;
        }
    }

    /// Power spectrum of one windowed frame, left in the first `SPECTRUM` entries of `re`.
    fn spectrum(&self, frame: &[f32], re: &mut [f32], im: &mut [f32]) {
        for (slot, source) in re.iter_mut().zip(&self.order) {
            *slot = frame.get(*source).copied().unwrap_or(0.0);
        }
        im.fill(0.0);
        let mut size = 2_usize;
        while size <= FFT_LEN {
            let half = size / 2;
            let stride = FFT_LEN.checked_div(size).unwrap_or(1);
            for (re_block, im_block) in re.chunks_exact_mut(size).zip(im.chunks_exact_mut(size)) {
                let (re_low, re_high) = re_block.split_at_mut(half);
                let (im_low, im_high) = im_block.split_at_mut(half);
                let pairs = re_low
                    .iter_mut()
                    .zip(im_low.iter_mut())
                    .zip(re_high.iter_mut().zip(im_high.iter_mut()));
                for (((a_re, a_im), (b_re, b_im)), (cos, sin)) in
                    pairs.zip(self.twiddles.iter().step_by(stride))
                {
                    let t_re = *b_re * cos - *b_im * sin;
                    let t_im = *b_re * sin + *b_im * cos;
                    *b_re = *a_re - t_re;
                    *b_im = *a_im - t_im;
                    *a_re += t_re;
                    *a_im += t_im;
                }
            }
            size = size.saturating_mul(2);
        }
        for (power, imaginary) in re.iter_mut().zip(im.iter()).take(SPECTRUM) {
            *power = f32::mul_add(*power, *power, imaginary * imaginary);
        }
    }
}

/// Kaldi's Hamming window: `0.54 - 0.46 cos(2 pi n / (N - 1))`.
fn hamming() -> Vec<f32> {
    (0..WINDOW)
        .map(|n| {
            let angle = 2.0 * PI * float_of(n) / float_of(WINDOW.saturating_sub(1));
            0.46_f32.mul_add(-angle.cos(), 0.54)
        })
        .collect()
}

/// Kaldi's mel scale.
fn mel(hz: f32) -> f32 {
    1127.0 * (hz / 700.0).ln_1p()
}

/// The 80 triangular filters over the first 256 bins of a 512-point spectrum.
fn mel_filters() -> Vec<Filter> {
    let bin_width = SAMPLE_RATE / float_of(FFT_LEN);
    let (mel_low, mel_high) = (mel(LOW_HZ), mel(HIGH_HZ));
    let delta = (mel_high - mel_low) / float_of(MEL_BINS.saturating_add(1));
    (0..MEL_BINS)
        .map(|bin| {
            let left = float_of(bin).mul_add(delta, mel_low);
            let center = left + delta;
            let right = center + delta;
            let weights: Vec<(usize, f32)> = (0..SPECTRUM)
                .filter_map(|index| {
                    let position = mel(float_of(index) * bin_width);
                    if position > left && position < right {
                        let weight = if position <= center {
                            (position - left) / (center - left)
                        } else {
                            (right - position) / (right - center)
                        };
                        Some((index, weight))
                    } else {
                        None
                    }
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

/// Input order of an in-place radix-2 FFT: position `k` reads the sample whose index is `k` with
/// its 9 bits reversed.
fn bit_reversal() -> Vec<usize> {
    let bits = FFT_LEN.trailing_zeros();
    (0..FFT_LEN)
        .map(|k| {
            k.reverse_bits()
                .checked_shr(usize::BITS.saturating_sub(bits))
                .unwrap_or(0)
        })
        .collect()
}

fn twiddles() -> Vec<(f32, f32)> {
    (0..FFT_LEN / 2)
        .map(|k| {
            let angle = -2.0 * PI * float_of(k) / float_of(FFT_LEN);
            (angle.cos(), angle.sin())
        })
        .collect()
}

/// Stacks frames the way `FunASR`'s LFR does. `features` is `MEL_BINS` numbers per frame; the result
/// is `ROW_LEN` numbers per row. An input with no frames gives no rows.
pub(super) fn lfr(features: &[f32]) -> Vec<f32> {
    let frames: Vec<&[f32]> = features
        .as_chunks::<MEL_BINS>()
        .0
        .iter()
        .map(<[f32; MEL_BINS]>::as_slice)
        .collect();
    let (Some(first), Some(last)) = (frames.first().copied(), frames.last().copied()) else {
        return Vec::new();
    };
    // Frames 0..LFR_LEFT_PAD are copies of the first frame; then the real ones; the tail is the
    // last frame repeated for as long as a window needs.
    let padded: Vec<&[f32]> = std::iter::repeat_n(first, LFR_LEFT_PAD)
        .chain(frames.iter().copied())
        .collect();
    let rows = frames.len().div_ceil(LFR_SHIFT);
    let mut out = Vec::with_capacity(rows.saturating_mul(ROW_LEN));
    for row in 0..rows {
        let start = row.saturating_mul(LFR_SHIFT);
        let window = padded
            .iter()
            .skip(start)
            .copied()
            .chain(std::iter::repeat(last))
            .take(LFR_WINDOW);
        for frame in window {
            out.extend_from_slice(frame);
        }
    }
    out
}

/// The model's mean and scale vectors.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cmvn {
    neg_mean: Vec<f32>,
    inv_stddev: Vec<f32>,
}

impl Cmvn {
    /// Parses the two comma-separated lists from the model's metadata. `None` unless both hold
    /// exactly `ROW_LEN` numbers.
    pub(super) fn parse(neg_mean: &str, inv_stddev: &str) -> Option<Self> {
        let neg_mean = numbers(neg_mean)?;
        let inv_stddev = numbers(inv_stddev)?;
        (neg_mean.len() == ROW_LEN && inv_stddev.len() == ROW_LEN).then_some(Self {
            neg_mean,
            inv_stddev,
        })
    }

    /// `(x + neg_mean) * inv_stddev` for every column of every row, in place.
    pub(super) fn apply(&self, rows: &mut [f32]) {
        for row in rows.as_chunks_mut::<ROW_LEN>().0 {
            for ((value, mean), scale) in row.iter_mut().zip(&self.neg_mean).zip(&self.inv_stddev) {
                *value = (*value + mean) * scale;
            }
        }
    }
}

fn numbers(list: &str) -> Option<Vec<f32>> {
    list.split(',')
        .map(|item| item.trim().parse::<f32>().ok().filter(|v| v.is_finite()))
        .collect()
}

/// A count or index as a float. Every value here is below 512, which `f32` holds exactly.
fn float_of(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::super::frontend_vectors::{FRAMES, REFERENCE, SIGNAL_LEN, signal};
    use super::*;

    fn close(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn fbank_matches_kaldi_native_fbank() {
        // Reference: kaldi-native-fbank 1.24.0 (the library sherpa-onnx uses) with the options in the
        // module comment, on `signal(1600)`. See `frontend_vectors.rs` for how it was made.
        let fbank = Fbank::new();
        let features = fbank.features(&signal(SIGNAL_LEN));
        assert_eq!(features.len() / MEL_BINS, 8);
        for (frame, expected) in FRAMES.iter().zip(REFERENCE.iter()) {
            let got: Vec<f32> = features
                .as_chunks::<MEL_BINS>()
                .0
                .get(*frame)
                .map(|f| f.to_vec())
                .unwrap_or_default();
            assert_eq!(got.len(), MEL_BINS, "frame {frame}");
            for (bin, (a, b)) in got.iter().zip(expected.iter()).enumerate() {
                assert!(
                    close(*a, *b, 0.02),
                    "frame {frame} bin {bin}: {a} against {b}"
                );
            }
        }
    }

    #[test]
    fn frame_count_follows_kaldi_with_snip_edges_on() {
        let fbank = Fbank::new();
        let frames = |n: usize| fbank.features(&vec![0.1; n]).len() / MEL_BINS;
        assert_eq!(frames(0), 0);
        assert_eq!(frames(399), 0);
        assert_eq!(frames(400), 1);
        assert_eq!(frames(559), 1);
        assert_eq!(frames(560), 2);
        assert_eq!(frames(16_000), 98);
    }

    #[test]
    fn silence_floors_at_the_log_of_epsilon() {
        let fbank = Fbank::new();
        let features = fbank.features(&[0.0; 1_600]);
        let floor = f32::EPSILON.ln();
        assert!(features.iter().all(|v| close(*v, floor, 1e-4)));
    }

    #[test]
    fn the_mel_filters_cover_the_band_and_peak_at_one() {
        let filters = mel_filters();
        assert_eq!(filters.len(), MEL_BINS);
        assert!(filters.iter().all(|f| !f.weights.is_empty()));
        let peak = filters
            .iter()
            .flat_map(|f| f.weights.iter())
            .copied()
            .fold(0.0_f32, f32::max);
        assert!(peak > 0.9 && peak <= 1.0, "{peak}");
        // First filter starts above 20 Hz (bin 1 is 31.25 Hz), last ends below 8000 Hz.
        assert!(filters.first().is_some_and(|f| f.first >= 1));
        assert!(
            filters
                .last()
                .is_some_and(|f| f.first.saturating_add(f.weights.len()) <= 256)
        );
    }

    #[test]
    fn the_fft_finds_a_pure_tone() {
        // 1000 Hz at 16 kHz is bin 32 of 512.
        let fbank = Fbank::new();
        let tone: Vec<f32> = (0..FFT_LEN)
            .map(|n| (2.0 * PI * 32.0 * f32::from(u16::try_from(n).unwrap_or(0)) / 512.0).sin())
            .collect();
        let (mut re, mut im) = (vec![0.0; FFT_LEN], vec![0.0; FFT_LEN]);
        let mut frame = tone;
        frame.truncate(WINDOW);
        fbank.spectrum(&frame, &mut re, &mut im);
        let loudest = re
            .iter()
            .take(SPECTRUM)
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| index);
        assert_eq!(loudest, Some(32));
    }

    fn rows(values: &[f32]) -> Vec<f32> {
        // One frame per value, every column of the frame holding that value.
        values.iter().flat_map(|v| vec![*v; MEL_BINS]).collect()
    }

    /// The first number of every stacked frame in row `row`.
    fn first_columns(stacked: &[f32], row: usize) -> Vec<f32> {
        stacked
            .as_chunks::<ROW_LEN>()
            .0
            .get(row)
            .map(|r| {
                r.as_chunks::<MEL_BINS>()
                    .0
                    .iter()
                    .filter_map(|f| f.first().copied())
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn lfr_pads_the_front_with_the_first_frame_and_stacks_seven() {
        // Frames 0..=9. Row 0 sees [0,0,0,0,1,2,3]; row 1 starts at padded 6: [3,4,5,6,7,8,9].
        let stacked = lfr(&rows(&[0., 1., 2., 3., 4., 5., 6., 7., 8., 9.]));
        assert_eq!(stacked.len(), 2 * ROW_LEN);
        let heads = |row: usize| first_columns(&stacked, row);
        assert_eq!(heads(0), [0., 0., 0., 0., 1., 2., 3.]);
        assert_eq!(heads(1), [3., 4., 5., 6., 7., 8., 9.]);
    }

    #[test]
    fn lfr_repeats_the_last_frame_when_the_window_runs_short() {
        // 8 frames give ceil(8 / 6) = 2 rows; row 1 is padded [3..=7] then 7 again twice.
        let stacked = lfr(&rows(&[0., 1., 2., 3., 4., 5., 6., 7.]));
        assert_eq!(stacked.len(), 2 * ROW_LEN);
        let second = first_columns(&stacked, 1);
        assert_eq!(second, [3., 4., 5., 6., 7., 7., 7.]);
        assert_eq!(lfr(&[]), Vec::<f32>::new());
    }

    #[test]
    fn cmvn_adds_the_negative_mean_then_scales() {
        let neg_mean = vec!["-1.5"; ROW_LEN].join(",");
        let inv_stddev = vec!["0.5"; ROW_LEN].join(",");
        let cmvn = Cmvn::parse(&neg_mean, &inv_stddev);
        let mut data = vec![3.5_f32; ROW_LEN * 2];
        if let Some(cmvn) = cmvn {
            cmvn.apply(&mut data);
        }
        assert!(data.iter().all(|v| close(*v, 1.0, 1e-6)));
    }

    #[test]
    fn cmvn_refuses_lists_of_the_wrong_length_or_with_junk() {
        let good = vec!["1"; ROW_LEN].join(",");
        let short = vec!["1"; ROW_LEN - 1].join(",");
        assert!(Cmvn::parse(&good, &good).is_some());
        assert!(Cmvn::parse(&short, &good).is_none());
        assert!(Cmvn::parse(&good, &short).is_none());
        assert!(Cmvn::parse(&good.replacen('1', "x", 1), &good).is_none());
        assert!(Cmvn::parse(&good.replacen('1', "NaN", 1), &good).is_none());
    }
}
