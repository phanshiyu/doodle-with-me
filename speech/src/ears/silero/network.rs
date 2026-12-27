//! The Silero voice activity network (v6, 8 kHz) in plain Rust: how likely 32 ms of audio is speech.
//!
//! The weights are Silero's, under the MIT licence in `SILERO_LICENSE`, compiled in from
//! `silero_vad_v6_8k.f32`: little-endian `f32`, one tensor after another, row-major. The
//! forward pass over each 256 new samples:
//!
//! 1. The last 32 samples of the chunk before, then the chunk, then 64 samples reflected off its end.
//! 2. A learned transform over windows of 128 samples, 64 apart: 4 frames of 65 magnitudes.
//! 3. Four convolutions of width 3 with `ReLU`, with strides 1, 2, 2, 1, down to one frame of 128.
//! 4. An LSTM of 128, which carries what was heard before, and a sigmoid over its output.
//!
//! It does no I/O. A stream keeps only the recurrent state, the context and the samples that do
//! not fill a chunk yet.

use std::sync::OnceLock;

/// Samples in one chunk: 32 ms at 8 kHz.
pub(super) const CHUNK: usize = 256;
/// Samples of the previous chunk that go in front of the next one.
const CONTEXT: usize = 32;
/// Samples reflected off the end.
const PAD: usize = 64;
/// Length of one transform filter.
const TAPS: usize = 128;
/// Samples between transform frames.
const HOP: usize = 64;
/// Magnitude bins per transform frame.
const BINS: usize = 65;
/// The size of the LSTM.
const HIDDEN: usize = 128;
/// Width of every convolution.
const KERNEL: usize = 3;
/// The convolutions: channels in, channels out, stride.
const LAYERS: [(usize, usize, usize); 4] =
    [(BINS, 128, 1), (128, 64, 2), (64, 64, 2), (64, 128, 1)];

const WEIGHTS: &[u8] = include_bytes!("silero_vad_v6_8k.f32");
/// How many numbers the weight file holds.
const WEIGHT_COUNT: usize = 235_649;
const _: () = assert!(WEIGHTS.len() == WEIGHT_COUNT * 4);

/// One convolution.
#[derive(Debug)]
struct Conv {
    inputs: usize,
    stride: usize,
    /// One row of `inputs * KERNEL` numbers per output channel.
    weights: Vec<f32>,
    bias: Vec<f32>,
}

/// The network's numbers.
#[derive(Debug)]
struct Weights {
    /// The transform: 65 cosine-like filters, then 65 sine-like ones.
    basis: Vec<f32>,
    convs: Vec<Conv>,
    input: Vec<f32>,
    recurrent: Vec<f32>,
    /// The two LSTM biases added together, since they are only ever used as a sum.
    lstm_bias: Vec<f32>,
    out: Vec<f32>,
    out_bias: f32,
}

impl Weights {
    fn parse(bytes: &[u8]) -> Self {
        let mut numbers = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b));
        let mut take = |count: usize| numbers.by_ref().take(count).collect::<Vec<f32>>();
        let basis = take(2 * BINS * TAPS);
        let convs = LAYERS
            .iter()
            .map(|&(inputs, outputs, stride)| Conv {
                inputs,
                stride,
                weights: take(outputs.saturating_mul(inputs).saturating_mul(KERNEL)),
                bias: take(outputs),
            })
            .collect();
        let input = take(4 * HIDDEN * HIDDEN);
        let input_bias = take(4 * HIDDEN);
        let recurrent = take(4 * HIDDEN * HIDDEN);
        let recurrent_bias = take(4 * HIDDEN);
        let out = take(HIDDEN);
        let out_bias = take(1).first().copied().unwrap_or(0.0);
        Self {
            basis,
            convs,
            input,
            recurrent,
            lstm_bias: input_bias
                .iter()
                .zip(&recurrent_bias)
                .map(|(a, b)| a + b)
                .collect(),
            out,
            out_bias,
        }
    }
}

/// The weights, read on first use.
fn weights() -> &'static Weights {
    static SHARED: OnceLock<Weights> = OnceLock::new();
    SHARED.get_or_init(|| Weights::parse(WEIGHTS))
}

/// The network's memory of one audio stream.
#[derive(Debug, Clone)]
pub(super) struct Silero {
    /// Samples that do not fill a chunk yet, scaled to -1..1.
    pending: Vec<f32>,
    /// The end of the last chunk. Empty before the first, which counts as zeros.
    context: Vec<f32>,
    /// LSTM state. Empty before the first chunk, which counts as zeros.
    hidden: Vec<f32>,
    cell: Vec<f32>,
}

impl Silero {
    /// A network that has heard nothing.
    pub(super) const fn new() -> Self {
        Self {
            pending: Vec::new(),
            context: Vec::new(),
            hidden: Vec::new(),
            cell: Vec::new(),
        }
    }

    /// Reads any number of samples and returns the speech probability of every chunk they finish,
    /// oldest first.
    pub(super) fn push(&mut self, samples: &[i16]) -> Vec<f32> {
        self.pending
            .extend(samples.iter().map(|s| f32::from(*s) / 32_768.0));
        let mut out = Vec::new();
        while self.pending.len() >= CHUNK {
            let rest = self.pending.split_off(CHUNK);
            let chunk = std::mem::replace(&mut self.pending, rest);
            out.push(self.forward(weights(), &chunk));
        }
        out
    }

    fn forward(&mut self, net: &Weights, chunk: &[f32]) -> f32 {
        self.context.resize(CONTEXT, 0.0);
        let mut signal = Vec::with_capacity(CONTEXT + CHUNK + PAD);
        signal.extend_from_slice(&self.context);
        signal.extend_from_slice(chunk);
        let reflected: Vec<f32> = signal.iter().rev().skip(1).take(PAD).copied().collect();
        signal.extend_from_slice(&reflected);
        self.context.clear();
        self.context
            .extend_from_slice(chunk.get(CHUNK - CONTEXT..).unwrap_or(&[]));

        let mut frames = magnitudes(&net.basis, &signal);
        for conv in &net.convs {
            frames = convolve(conv, &frames);
        }
        self.recur(net, &frames);

        let activation: f32 = net
            .out
            .iter()
            .zip(&self.hidden)
            .map(|(w, h)| w * h.max(0.0))
            .sum();
        sigmoid(activation + net.out_bias)
    }

    /// One LSTM step. The gates are stored in `PyTorch`'s order: input, forget, cell, output.
    fn recur(&mut self, net: &Weights, x: &[f32]) {
        self.hidden.resize(HIDDEN, 0.0);
        self.cell.resize(HIDDEN, 0.0);
        let gates: Vec<f32> = net
            .input
            .as_chunks::<HIDDEN>()
            .0
            .iter()
            .zip(net.recurrent.as_chunks::<HIDDEN>().0)
            .zip(&net.lstm_bias)
            .map(|((from_x, from_h), bias)| dot(from_x, x) + dot(from_h, &self.hidden) + bias)
            .collect();
        let mut parts = gates.as_chunks::<HIDDEN>().0.iter();
        let (Some(input), Some(forget), Some(new), Some(output)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let state = self.cell.iter_mut().zip(self.hidden.iter_mut());
        for ((((cell, hidden), i), f), (g, o)) in
            state.zip(input).zip(forget).zip(new.iter().zip(output))
        {
            *cell = sigmoid(*f).mul_add(*cell, sigmoid(*i) * g.tanh());
            *hidden = sigmoid(*o) * cell.tanh();
        }
    }
}

fn sigmoid(value: f32) -> f32 {
    1.0 / (1.0 + (-value).exp())
}

/// The dot product of two slices, summed in eight lanes so the compiler can use vector
/// instructions (a plain float sum has to be added strictly in order).
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a_lanes, a_rest) = a.as_chunks::<8>();
    let (b_lanes, b_rest) = b.as_chunks::<8>();
    let mut sums = [0.0_f32; 8];
    for (x, y) in a_lanes.iter().zip(b_lanes) {
        for ((sum, x), y) in sums.iter_mut().zip(x).zip(y) {
            *sum += x * y;
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    sums.iter().sum::<f32>() + rest
}

/// The transform: `BINS` magnitudes for each window of the signal, frame after frame.
fn magnitudes(basis: &[f32], signal: &[f32]) -> Vec<f32> {
    let (real, imaginary) = basis.split_at(basis.len() / 2);
    let mut out = Vec::new();
    for window in signal.windows(TAPS).step_by(HOP) {
        out.extend(
            real.as_chunks::<TAPS>()
                .0
                .iter()
                .zip(imaginary.as_chunks::<TAPS>().0)
                .map(|(re, im)| dot(re, window).hypot(dot(im, window))),
        );
    }
    out
}

/// One convolution with a frame of zeros on either side, then `ReLU`. Frames lie one after another,
/// each holding one number per channel.
fn convolve(conv: &Conv, frames: &[f32]) -> Vec<f32> {
    let zeros = vec![0.0_f32; conv.inputs];
    let count = frames.len().checked_div(conv.inputs).unwrap_or(0);
    let frame = |index: Option<usize>| {
        index
            .and_then(|i| frames.chunks_exact(conv.inputs.max(1)).nth(i))
            .unwrap_or(&zeros)
    };
    let mut out = Vec::new();
    // The values under the kernel, laid out as the weights are: by channel, then by time.
    let mut under = Vec::with_capacity(conv.inputs.saturating_mul(KERNEL));
    for time in (0..count).step_by(conv.stride.max(1)) {
        under.clear();
        let before = frame(time.checked_sub(1));
        let here = frame(Some(time));
        let after = frame(time.checked_add(1));
        for ((a, b), c) in before.iter().zip(here).zip(after) {
            under.extend_from_slice(&[*a, *b, *c]);
        }
        out.extend(
            conv.weights
                .chunks_exact(conv.inputs.saturating_mul(KERNEL).max(1))
                .zip(&conv.bias)
                .map(|(row, bias)| (dot(row, &under) + bias).max(0.0)),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIP: &[u8] = include_bytes!("voicelike_8k.i16");
    const EXPECTED: &[u8] = include_bytes!("voicelike_8k.expected.f32");

    fn clip() -> Vec<i16> {
        CLIP.as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect()
    }

    #[test]
    fn matches_the_reference_model_on_every_chunk() {
        let expected: Vec<f32> = EXPECTED
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let got = Silero::new().push(&clip());
        assert_eq!(expected.len(), 80);
        assert_eq!(got.len(), expected.len());
        for (index, (got, want)) in got.iter().zip(&expected).enumerate() {
            assert!((got - want).abs() < 1e-3, "chunk {index}: {got} != {want}");
        }
    }

    #[test]
    fn the_size_of_the_pieces_does_not_matter() {
        let samples = clip();
        let whole = Silero::new().push(&samples);
        for size in [1, 97, 160, 255, 257, 1_000] {
            let mut net = Silero::new();
            let pieces: Vec<f32> = samples.chunks(size).flat_map(|p| net.push(p)).collect();
            assert_eq!(pieces, whole, "pieces of {size}");
        }
    }
}
