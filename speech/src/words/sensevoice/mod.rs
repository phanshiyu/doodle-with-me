//! `SenseVoice`-Small (int8) on ONNX Runtime behind the [`Recogniser`] interface, English only
//! for now.

mod decode;
mod frontend;
#[cfg(test)]
mod frontend_vectors;
/// The sound both front ends are checked on.
#[cfg(test)]
pub(super) use frontend_vectors::signal as test_signal;

use std::path::Path;

use frontend::{Cmvn, Fbank, ROW_LEN, lfr};
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;

use super::text::Tokens;
use super::{Heard, Recogniser, WordsError};
use crate::sound::to_float;

/// Threads for the model, so it leaves cores to the voice and the rest of the computer.
const THREADS: usize = 2;

/// The longest sound one reading takes.
const MOST_SAMPLES: usize = 16_000 * 40;

/// The loaded model and its tables.
pub(super) struct SenseVoice {
    session: Session,
    /// The model's own ids for English and for writing punctuation.
    english: i32,
    with_itn: i32,
    cmvn: Cmvn,
    tokens: Tokens,
    fbank: Fbank,
}

impl std::fmt::Debug for SenseVoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SenseVoice").finish_non_exhaustive()
    }
}

impl SenseVoice {
    /// Loads the model and runs it once, so the first real words do not pay for set-up.
    pub(super) fn load(
        runtime: &Environment,
        model: &Path,
        tokens: &Path,
    ) -> Result<Self, WordsError> {
        let broken = |why: &str| WordsError::Load(why.to_owned());
        let tokens = std::fs::read_to_string(tokens)
            .ok()
            .and_then(|text| Tokens::parse(&text))
            .ok_or_else(|| broken("the token list cannot be read"))?;
        let session =
            session(runtime, model).map_err(|error| WordsError::Load(error.to_string()))?;
        let (english, with_itn, cmvn) = {
            let metadata = session
                .metadata()
                .map_err(|error| WordsError::Load(error.to_string()))?;
            let number = |key: &str| {
                metadata
                    .custom(key)
                    .and_then(|v| v.trim().parse::<i32>().ok())
            };
            // Refuse a model that does not match what the front end makes.
            let matches = number("lfr_window_size") == i32::try_from(frontend::LFR_WINDOW).ok()
                && number("lfr_window_shift") == i32::try_from(frontend::LFR_SHIFT).ok()
                && number("vocab_size") == i32::try_from(tokens.len()).ok();
            let cmvn = metadata
                .custom("neg_mean")
                .zip(metadata.custom("inv_stddev"))
                .and_then(|(mean, scale)| Cmvn::parse(&mean, &scale));
            match (matches, number("lang_en"), number("with_itn"), cmvn) {
                (true, Some(english), Some(with_itn), Some(cmvn)) => (english, with_itn, cmvn),
                _ => return Err(broken("the model does not match its front end")),
            }
        };
        let mut words = Self {
            session,
            english,
            with_itn,
            cmvn,
            tokens,
            fbank: Fbank::new(),
        };
        words.transcribe(&vec![0; 24_000])?;
        Ok(words)
    }
}

impl Recogniser for SenseVoice {
    fn transcribe(&mut self, samples: &[i16]) -> Result<Heard, WordsError> {
        if samples.len() > MOST_SAMPLES {
            return Err(WordsError::TooLong);
        }
        let mut rows = lfr(&self.fbank.features(&to_float(samples)));
        self.cmvn.apply(&mut rows);
        let count = rows.len() / ROW_LEN;
        if count == 0 {
            return Ok(Heard::default());
        }
        let length = i32::try_from(count).map_err(|_| WordsError::Run)?;
        let run = |_: ort::Error| WordsError::Run;
        let x = Tensor::from_array(([1, count, ROW_LEN], rows)).map_err(run)?;
        let x_length = Tensor::from_array(([1], vec![length])).map_err(run)?;
        let language = Tensor::from_array(([1], vec![self.english])).map_err(run)?;
        let text_norm = Tensor::from_array(([1], vec![self.with_itn])).map_err(run)?;
        let outputs = self
            .session
            .run(ort::inputs![
                "x" => x,
                "x_length" => x_length,
                "language" => language,
                "text_norm" => text_norm
            ])
            .map_err(run)?;
        let (shape, scores) = outputs
            .get("logits")
            .ok_or(WordsError::Run)?
            .try_extract_tensor::<f32>()
            .map_err(run)?;
        if shape.last().and_then(|n| usize::try_from(*n).ok()) != Some(self.tokens.len()) {
            return Err(WordsError::Run);
        }
        Ok(decode::read(&self.tokens, scores))
    }
}

fn session(runtime: &Environment, model: &Path) -> ort::Result<Session> {
    Session::builder(runtime)?
        .with_optimization_level(GraphOptimizationLevel::Level3)?
        .with_intra_threads(THREADS)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .commit_from_file(model)
}
