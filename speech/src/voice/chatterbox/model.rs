//! Running Chatterbox Turbo's three parts on ONNX Runtime: the language model that writes speech
//! tokens one at a time, and the decoder that makes sound of them.

use std::path::Path;

use ort::environment::Environment;
use ort::memory::Allocator;
use ort::session::builder::{GraphOptimizationLevel, SessionBuilder};
use ort::session::{RunOptions, Session, SessionInputValue};
use ort::value::{DynTensor, DynValue, Tensor, TensorElementType};

use super::graph::{self, Spread};
use super::noise;
use super::sample::{self, Random};
use super::speaker::{CONDITION_WIDTH, EMBEDDING, FEATURE_WIDTH, Voice};
use crate::voice::VoiceError;

/// Speech tokens are below this; above are the marks that start and stop.
pub(super) const START: usize = 6_561;
const STOP: usize = 6_562;
/// The size of the token table.
const TOKENS: usize = 6_563;
/// The token of silence, put after what was said so the decoder can end it.
const SILENCE: i64 = 4_299;
const SILENCE_TOKENS: usize = 3;
/// Threads for each of the two big parts, which run side by side.
const THREADS: usize = 4;

/// The language model, one token a step.
pub(super) struct Writer {
    model: Session,
    embed: Session,
    /// The names of its memory: what goes in, and what comes back for each.
    memory: Vec<(String, String)>,
    /// Heads and width of that memory.
    heads: usize,
    width: usize,
}

/// Which noise every decoding gets: of twenty tried, the one with the least spread in pitch that
/// lost no words. See docs/evals.md.
pub(super) const NOISE_SEED: u64 = 2;
/// The noise inputs are cut down to what each decoding needs, so they only have to be big enough:
/// rows for the widest of them, and this many frames a token and samples a frame.
const NOISE_ROWS: [usize; 4] = [80, 80, 9, 9];
const NOISE_A_TOKEN: [usize; 4] = [2, 2, 0, 960];
const NOISE_SLACK: usize = 960;

/// The part that turns speech tokens into sound.
pub(super) struct Decoder {
    model: Session,
    /// The model's random nodes, which are inputs as we load it.
    noise: Vec<(String, Spread)>,
    pub(super) seed: u64,
    /// Fresh noise for every decoding, as the model draws it untouched: to measure against.
    #[cfg(test)]
    pub(super) drifting: bool,
}

fn run(_: ort::Error) -> VoiceError {
    VoiceError::Run
}

fn load(error: impl std::fmt::Display) -> VoiceError {
    VoiceError::Load(error.to_string())
}

fn builder(runtime: &Environment, threads: usize, spin: bool) -> ort::Result<SessionBuilder> {
    Ok(Session::builder(runtime)?
        .with_optimization_level(GraphOptimizationLevel::Level3)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(spin)?
        .with_inter_threads(1)?)
}

fn session(
    runtime: &Environment,
    model: &Path,
    threads: usize,
    spin: bool,
) -> ort::Result<Session> {
    builder(runtime, threads, spin)?.commit_from_file(model)
}

impl Writer {
    pub(super) fn load(
        runtime: &Environment,
        model: &Path,
        embed: &Path,
    ) -> Result<Self, VoiceError> {
        let broken = || load("the language model does not match this adapter");
        let model = session(runtime, model, THREADS, true).map_err(load)?;
        let embed = session(runtime, embed, 1, false).map_err(load)?;
        let memory: Vec<(String, String)> = model
            .inputs()
            .iter()
            .filter_map(|input| {
                let name = input.name();
                let rest = name.strip_prefix("past_key_values")?;
                Some((name.to_owned(), format!("present{rest}")))
            })
            .collect();
        let size = |axis: usize| {
            let input = model
                .inputs()
                .iter()
                .find(|input| input.name().starts_with("past_key_values"))?;
            let shape = input.dtype().tensor_shape()?;
            usize::try_from(*shape.get(axis)?).ok()
        };
        let (heads, width) = (size(1).ok_or_else(broken)?, size(3).ok_or_else(broken)?);
        Ok(Self {
            model,
            embed,
            memory,
            heads,
            width,
        })
    }

    /// The vectors the language model reads for these ids, one after another.
    fn embed(&mut self, ids: &[i64], options: &RunOptions) -> Result<Vec<f32>, VoiceError> {
        let ids = Tensor::from_array(([1, ids.len()], ids.to_vec())).map_err(run)?;
        let outputs = self
            .embed
            .run_with_options(ort::inputs!["input_ids" => ids], options)
            .map_err(run)?;
        let (_, vectors) = outputs
            .get("inputs_embeds")
            .ok_or(VoiceError::Run)?
            .try_extract_tensor::<f32>()
            .map_err(run)?;
        Ok(vectors.to_vec())
    }

    /// Writes the speech tokens for `ids`, handing each to `token` until it says to stop, the
    /// model ends, or there are `limit` of them.
    pub(super) fn write(
        &mut self,
        voice: &Voice,
        ids: &[i64],
        seed: u64,
        limit: usize,
        options: &RunOptions,
        token: &mut dyn FnMut(i64) -> bool,
    ) -> Result<(), VoiceError> {
        let mut vectors = voice.condition.clone();
        vectors.extend(self.embed(ids, options)?);
        // The memory of the first step is empty. Its numbers are 16 bit floats, which are never
        // read here: what the model gives back goes straight in again.
        let allocator = Allocator::default();
        let mut memory: Vec<DynValue> = (0..self.memory.len())
            .map(|_| {
                let shape = [
                    1,
                    i64::try_from(self.heads).unwrap_or(0),
                    0,
                    i64::try_from(self.width).unwrap_or(0),
                ];
                DynTensor::new(&allocator, TensorElementType::Float16, shape)
                    .map(DynTensor::into_dyn)
                    .map_err(run)
            })
            .collect::<Result<_, _>>()?;
        let mut said = vec![false; TOKENS];
        if let Some(start) = said.get_mut(START) {
            *start = true;
        }
        let mut random = Random::new(seed);
        let mut total = vectors.len() / CONDITION_WIDTH;
        let mut new = total;
        for _ in 0..limit {
            let first = i64::try_from(total.saturating_sub(new)).map_err(|_| VoiceError::Run)?;
            let end = i64::try_from(total).map_err(|_| VoiceError::Run)?;
            let positions: Vec<i64> = (first..end).collect();
            let vectors_in =
                Tensor::from_array(([1, new, CONDITION_WIDTH], vectors)).map_err(run)?;
            let mask = Tensor::from_array(([1, total], vec![1_i64; total])).map_err(run)?;
            let positions = Tensor::from_array(([1, new], positions)).map_err(run)?;
            let mut inputs: Vec<(&str, SessionInputValue<'_>)> = vec![
                ("inputs_embeds", vectors_in.into()),
                ("attention_mask", mask.into()),
                ("position_ids", positions.into()),
            ];
            let names = self.memory.iter();
            inputs.extend(
                names
                    .zip(std::mem::take(&mut memory))
                    .map(|((name, _), value)| (name.as_str(), value.into())),
            );
            let mut outputs = self.model.run_with_options(inputs, options).map_err(run)?;
            let chosen = {
                let (_, scores) = outputs
                    .get("logits")
                    .ok_or(VoiceError::Run)?
                    .try_extract_tensor::<f32>()
                    .map_err(run)?;
                let last = scores
                    .len()
                    .checked_sub(TOKENS)
                    .and_then(|from| scores.get(from..))
                    .ok_or(VoiceError::Run)?;
                sample::next(last, &said, &mut random)
            };
            if chosen == STOP {
                break;
            }
            if let Some(heard) = said.get_mut(chosen) {
                *heard = true;
            }
            memory = self
                .memory
                .iter()
                .map(|(_, present)| outputs.remove(present).ok_or(VoiceError::Run))
                .collect::<Result<_, _>>()?;
            drop(outputs);
            let id = i64::try_from(chosen).map_err(|_| VoiceError::Run)?;
            if !token(id) {
                break;
            }
            vectors = self.embed(&[id], options)?;
            new = 1;
            total = total.saturating_add(1);
        }
        Ok(())
    }
}

impl Decoder {
    pub(super) fn load(runtime: &Environment, model: &Path) -> Result<Self, VoiceError> {
        let broken = || load("the decoder does not match this adapter");
        let rewritten = graph::rewrite(&std::fs::read(model).map_err(load)?).ok_or_else(broken)?;
        if rewritten.inputs.len() != NOISE_ROWS.len() {
            return Err(broken());
        }
        // Its weights are in a file beside it, which a model loaded from memory must be told.
        let folder = model.parent().and_then(Path::to_str).ok_or_else(broken)?;
        let session = builder(runtime, THREADS, false)
            .and_then(|builder| {
                Ok(builder.with_config_entry(
                    "session.model_external_initializers_file_folder_path",
                    folder,
                )?)
            })
            .and_then(|mut builder| builder.commit_from_memory(&rewritten.model))
            .map_err(load)?;
        Ok(Self {
            model: session,
            noise: rewritten.inputs,
            seed: NOISE_SEED,
            #[cfg(test)]
            drifting: false,
        })
    }

    /// The sound of these speech tokens in the voice.
    pub(super) fn sound(
        &mut self,
        voice: &Voice,
        tokens: &[i64],
        options: &RunOptions,
    ) -> Result<Vec<f32>, VoiceError> {
        #[cfg(test)]
        if self.drifting {
            self.seed = self.seed.wrapping_add(1);
        }
        let mut all = voice.prompt.clone();
        all.extend_from_slice(tokens);
        all.extend([SILENCE; SILENCE_TOKENS]);
        let frames = voice.features.len() / FEATURE_WIDTH;
        let length = all.len();
        let tokens = Tensor::from_array(([1, length], all)).map_err(run)?;
        let speaker = Tensor::from_array(([1, EMBEDDING], voice.embedding.clone())).map_err(run)?;
        let features = Tensor::from_array(([1, frames, FEATURE_WIDTH], voice.features.clone()))
            .map_err(run)?;
        let mut inputs: Vec<(&str, SessionInputValue<'_>)> = vec![
            ("speech_tokens", tokens.into()),
            ("speaker_embeddings", speaker.into()),
            ("speaker_features", features.into()),
        ];
        let sizes = NOISE_ROWS.into_iter().zip(NOISE_A_TOKEN);
        for ((input, (name, spread)), (rows, a_token)) in self.noise.iter().enumerate().zip(sizes) {
            let long = length.saturating_mul(a_token).saturating_add(NOISE_SLACK);
            // The phase of each harmonic is one number, however long the sound.
            let long = if a_token == 0 { 1 } else { long };
            let drawn = noise::draw(self.seed, input, *spread, rows, long);
            let tensor = Tensor::from_array(([1, rows, long], drawn)).map_err(run)?;
            inputs.push((name.as_str(), tensor.into()));
        }
        let outputs = self.model.run_with_options(inputs, options).map_err(run)?;
        let (_, sound) = outputs
            .get("waveform")
            .ok_or(VoiceError::Run)?
            .try_extract_tensor::<f32>()
            .map_err(run)?;
        Ok(sound.to_vec())
    }
}
