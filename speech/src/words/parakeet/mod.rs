//! NVIDIA's Parakeet transducers (int8) on ONNX Runtime behind the [`Recogniser`] interface,
//! English only. One adapter for all of them: the files say how many mel bins they read, how big
//! their memory is, and whether they say how far to move.

mod decode;
mod frontend;
#[cfg(test)]
mod frontend_vectors;

use std::path::Path;

use decode::{Network, greedy};
use frontend::Features;
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;

use super::text::{Bar, Tokens, WORD_START, settle};
use super::{Heard, Recogniser, WordsError};
use crate::sound::to_float;

/// Threads for the encoder, which is nearly all of the work.
const THREADS: usize = 4;
/// The longest sound one reading takes.
const MOST_SAMPLES: usize = 16_000 * 40;
/// The fewest frames worth reading: a tenth of a second.
const FEWEST_FRAMES: usize = 10;
/// What `sure` and too unsure to keep mean for these models. Measured on noise and short answers
/// with `scripts/eval hearing`.
const BAR: Bar = Bar {
    keep: 0.3,
    sure: 0.6,
};

/// The model files.
#[derive(Debug)]
pub(super) struct Files<'a> {
    pub(super) encoder: &'a Path,
    pub(super) decoder: &'a Path,
    pub(super) joiner: &'a Path,
    pub(super) tokens: &'a Path,
}

pub(super) struct Parakeet {
    encoder: Session,
    parts: Parts,
    features: Features,
    bins: usize,
    tokens: Tokens,
}

/// The decoder and joiner, and what is needed to call them.
struct Parts {
    decoder: Session,
    joiner: Session,
    /// The names of the decoder's two memory inputs, which differ from export to export.
    memory_names: [String; 2],
    /// Layers and width of that memory.
    layers: usize,
    width: usize,
}

impl std::fmt::Debug for Parakeet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parakeet").finish_non_exhaustive()
    }
}

fn run(_: ort::Error) -> WordsError {
    WordsError::Run
}

fn load(error: impl std::fmt::Display) -> WordsError {
    WordsError::Load(error.to_string())
}

impl Parakeet {
    /// Loads the model and runs it once, so the first real words do not pay for set-up.
    pub(super) fn load(runtime: &Environment, files: &Files<'_>) -> Result<Self, WordsError> {
        let broken = || load("the model does not match this adapter");
        let tokens = std::fs::read_to_string(files.tokens)
            .ok()
            .and_then(|text| Tokens::parse(&text))
            .ok_or_else(|| load("the token list cannot be read"))?;
        let encoder = session(runtime, files.encoder, THREADS).map_err(load)?;
        let decoder = session(runtime, files.decoder, 1).map_err(load)?;
        let joiner = session(runtime, files.joiner, 1).map_err(load)?;
        let (bins, width, layers) = {
            let metadata = encoder.metadata().map_err(load)?;
            let number = |key: &str| {
                metadata
                    .custom(key)
                    .and_then(|value| value.trim().parse::<usize>().ok())
            };
            // The front end only does this one kind of normalisation.
            if metadata.custom("normalize_type").as_deref() != Some("per_feature")
                || number("vocab_size") != tokens.len().checked_sub(1)
            {
                return Err(broken());
            }
            // The 110M export leaves the number of bins out; it is in the input's shape.
            let bins = number("feat_dim")
                .or_else(|| dimension(&encoder, 0, 1))
                .ok_or_else(broken)?;
            let width = number("pred_hidden").ok_or_else(broken)?;
            let layers = number("pred_rnn_layers").ok_or_else(broken)?;
            (bins, width, layers)
        };
        let memory_names = match decoder.inputs() {
            [_, _, first, second] => [first.name().to_owned(), second.name().to_owned()],
            _ => return Err(broken()),
        };
        let mut words = Self {
            encoder,
            parts: Parts {
                decoder,
                joiner,
                memory_names,
                layers,
                width,
            },
            features: Features::new(bins),
            bins,
            tokens,
        };
        words.transcribe(&vec![1_000; 24_000])?;
        Ok(words)
    }

    /// The sound as the encoder's frames: their width, and one after another.
    fn encode(&mut self, features: Vec<f32>, frames: usize) -> Result<Encoded, WordsError> {
        let length = i64::try_from(frames).map_err(|_| WordsError::Run)?;
        let audio = Tensor::from_array(([1, self.bins, frames], features)).map_err(run)?;
        let length = Tensor::from_array(([1], vec![length])).map_err(run)?;
        let outputs = self
            .encoder
            .run(ort::inputs!["audio_signal" => audio, "length" => length])
            .map_err(run)?;
        let (shape, data) = outputs
            .get("outputs")
            .ok_or(WordsError::Run)?
            .try_extract_tensor::<f32>()
            .map_err(run)?;
        let &[1, width, total] = &shape[..] else {
            return Err(WordsError::Run);
        };
        let (_, used) = outputs
            .get("encoded_lengths")
            .ok_or(WordsError::Run)?
            .try_extract_tensor::<i64>()
            .map_err(run)?;
        let size = |n: i64| usize::try_from(n).map_err(|_| WordsError::Run);
        Ok(Encoded {
            width: size(width)?,
            total: size(total)?,
            used: size(used.first().copied().unwrap_or(0))?,
            data: data.to_vec(),
        })
    }

    fn read(&self, tokens: &[(usize, f32)]) -> Heard {
        let mut text = String::new();
        let mut confidences = Vec::new();
        for &(token, probability) in tokens {
            let piece = self.tokens.piece(token);
            text.push_str(&piece.replace(WORD_START, " "));
            if piece.chars().any(char::is_alphanumeric) {
                confidences.push(probability);
            }
        }
        settle(&text, &confidences, BAR)
    }
}

/// What the encoder made: `total` frames of `width`, stored a width at a time, of which the first
/// `used` hold sound.
struct Encoded {
    width: usize,
    total: usize,
    used: usize,
    data: Vec<f32>,
}

struct Decoding<'a> {
    parts: &'a mut Parts,
    encoded: &'a Encoded,
}

/// The prediction network's output and memory.
struct Step {
    out: Vec<f32>,
    memory: [Vec<f32>; 2],
}

impl Network for Decoding<'_> {
    type Step = Step;

    fn predict(&mut self, token: usize, after: Option<&Step>) -> Result<Step, WordsError> {
        let parts = &mut *self.parts;
        let shape = [parts.layers, 1, parts.width];
        let empty = vec![0.0; parts.layers.saturating_mul(parts.width)];
        let memory = |n: usize| {
            let kept = after.and_then(|step| step.memory.get(n));
            Tensor::from_array((shape, kept.unwrap_or(&empty).clone())).map_err(run)
        };
        let token = i32::try_from(token).map_err(|_| WordsError::Run)?;
        let targets = Tensor::from_array(([1, 1], vec![token])).map_err(run)?;
        let length = Tensor::from_array(([1], vec![1_i32])).map_err(run)?;
        let [first, second] = &parts.memory_names;
        let outputs = parts
            .decoder
            .run(vec![
                ("targets", SessionInputValue::from(targets)),
                ("target_length", length.into()),
                (first.as_str(), memory(0)?.into()),
                (second.as_str(), memory(1)?.into()),
            ])
            .map_err(run)?;
        let value = |n: usize| {
            outputs
                .values()
                .nth(n)
                .ok_or(WordsError::Run)?
                .try_extract_tensor::<f32>()
                .map(|(_, data)| data.to_vec())
                .map_err(run)
        };
        // The second output is a length.
        Ok(Step {
            out: value(0)?,
            memory: [value(2)?, value(3)?],
        })
    }

    fn join(&mut self, frame: usize, step: &Step) -> Result<Vec<f32>, WordsError> {
        let Encoded {
            width, total, data, ..
        } = self.encoded;
        let column: Vec<f32> = data
            .iter()
            .skip(frame)
            .step_by((*total).max(1))
            .copied()
            .collect();
        let sound = Tensor::from_array(([1, *width, 1], column)).map_err(run)?;
        let said = Tensor::from_array(([1, step.out.len(), 1], step.out.clone())).map_err(run)?;
        let outputs = self
            .parts
            .joiner
            .run(ort::inputs!["encoder_outputs" => sound, "decoder_outputs" => said])
            .map_err(run)?;
        let (_, scores) = outputs
            .get("outputs")
            .ok_or(WordsError::Run)?
            .try_extract_tensor::<f32>()
            .map_err(run)?;
        Ok(scores.to_vec())
    }
}

impl Recogniser for Parakeet {
    fn transcribe(&mut self, samples: &[i16]) -> Result<Heard, WordsError> {
        if samples.len() > MOST_SAMPLES {
            return Err(WordsError::TooLong);
        }
        let (features, frames) = self.features.of(&to_float(samples));
        // Digital silence would be scaled up into something to read.
        if frames < FEWEST_FRAMES || samples.iter().all(|sample| *sample == 0) {
            return Ok(Heard::default());
        }
        let encoded = self.encode(features, frames)?;
        let mut decoding = Decoding {
            parts: &mut self.parts,
            encoded: &encoded,
        };
        let tokens = greedy(
            &mut decoding,
            encoded.used.min(encoded.total),
            self.tokens.len(),
        )?;
        Ok(self.read(&tokens))
    }
}

/// One fixed dimension of a model input.
fn dimension(session: &Session, input: usize, axis: usize) -> Option<usize> {
    let shape = session.inputs().get(input)?.dtype().tensor_shape()?;
    usize::try_from(*shape.get(axis)?).ok()
}

fn session(runtime: &Environment, model: &Path, threads: usize) -> ort::Result<Session> {
    Session::builder(runtime)?
        .with_optimization_level(GraphOptimizationLevel::Level3)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .commit_from_file(model)
}
