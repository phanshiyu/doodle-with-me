//! Kokoro-82M (int8) on ONNX Runtime behind the [`Speaker`] interface.

mod espeak;
mod plan;
mod vocab;

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use doodle_speech_protocol::Word;
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{RunOptions, Session};
use ort::value::Tensor;
use plan::{Piece, Text};
use vocab::PAD;

use super::{Cancel, Speaker, Speech, VoiceError};
use crate::sound::{audible, from_float};

/// The model's output rate.
const RATE: u32 = 24_000;
/// Samples per millisecond at that rate.
const PER_MS: usize = 24;
/// The voice file holds one style vector for each phoneme count.
const STYLE_ROWS: usize = 510;
/// From about this length on, the styles of a voice are nearly the same.
const STEADY_ROW: usize = 70;
const STYLE_LEN: usize = 256;
const THREADS: usize = 2;

/// A chunk ready for the model.
struct Ready {
    ids: Vec<i64>,
    pieces: Vec<Piece>,
}

/// The loaded model and voice.
pub(super) struct Kokoro {
    session: Session,
    ids_input: String,
    audio_output: String,
    styles: Vec<f32>,
    /// The espeak-ng voice that makes the phonemes, such as `en-us`.
    language: String,
}

impl std::fmt::Debug for Kokoro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kokoro").finish_non_exhaustive()
    }
}

impl Kokoro {
    /// Loads the model and the voice, and says one word so the first sentence does not pay for
    /// set-up.
    pub(super) fn load(
        runtime: &Environment,
        model: &Path,
        style: &Path,
        language: &str,
    ) -> Result<Self, VoiceError> {
        let broken = |why: &str| VoiceError::Load(why.to_owned());
        let bytes = std::fs::read(style).map_err(|_| broken("the voice file cannot be read"))?;
        let (floats, rest) = bytes.as_chunks::<4>();
        if !rest.is_empty() || floats.len() != STYLE_ROWS * STYLE_LEN {
            return Err(broken("the voice file is the wrong size"));
        }
        let styles = floats.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let session =
            session(runtime, model).map_err(|error| VoiceError::Load(error.to_string()))?;
        let ids_input = session
            .inputs()
            .iter()
            .map(|input| input.name().to_owned())
            .find(|name| name == "input_ids" || name == "tokens")
            .ok_or_else(|| broken("the model has unexpected inputs"))?;
        let audio_output = session
            .outputs()
            .first()
            .map(|output| output.name().to_owned())
            .ok_or_else(|| broken("the model has no output"))?;
        let mut voice = Self {
            session,
            ids_input,
            audio_output,
            styles,
            language: language.to_owned(),
        };
        voice.say(0, "Hello.", &Cancel::default(), &mut |_| {})?;
        Ok(voice)
    }

    /// One run of the model. `None` when the sentence was cancelled before or during it.
    fn run(
        &mut self,
        sentence: u64,
        ids: &[i64],
        cancel: &Cancel,
    ) -> Result<Option<Vec<i16>>, VoiceError> {
        let started = Instant::now();
        let row = style_row(ids.len());
        let style: Vec<f32> = self
            .styles
            .iter()
            .skip(row.saturating_mul(STYLE_LEN))
            .take(STYLE_LEN)
            .copied()
            .collect();
        let mut padded = Vec::with_capacity(ids.len().saturating_add(2));
        padded.push(PAD);
        padded.extend_from_slice(ids);
        padded.push(PAD);
        let failed = |_: ort::Error| VoiceError::Run;
        let length = padded.len();
        let padded = Tensor::from_array(([1, length], padded)).map_err(failed)?;
        let style = Tensor::from_array(([1, STYLE_LEN], style)).map_err(failed)?;
        let speed = Tensor::from_array(([1], vec![1.0_f32])).map_err(failed)?;
        let options = Arc::new(RunOptions::new().map_err(failed)?);
        let stopper = Arc::clone(&options);
        let stop = move || {
            if stopper.terminate().is_err() {
                // The run then finishes and its sound is dropped, which is only slower.
                tracing::warn!("a model run could not be stopped");
            }
        };
        if !cancel.begin(sentence, Box::new(stop)) {
            return Ok(None);
        }
        let audio = self
            .session
            .run_with_options(
                ort::inputs![self.ids_input.as_str() => padded, "style" => style, "speed" => speed],
                &options,
            )
            .and_then(|outputs| {
                outputs
                    .get(self.audio_output.as_str())
                    .map(|value| {
                        value
                            .try_extract_tensor::<f32>()
                            .map(|(_, a)| from_float(a))
                    })
                    .transpose()
            });
        cancel.end();
        // A stopped run comes back as an error, which is not a fault.
        if cancel.is_cancelled(sentence) {
            return Ok(None);
        }
        let audio = audio.map_err(failed)?.ok_or(VoiceError::Run)?;
        tracing::debug!(
            symbols = length,
            samples = audio.len(),
            ms = started.elapsed().as_millis(),
            "chunk synthesised"
        );
        Ok(Some(audio))
    }
}

/// Which style a chunk of this many symbols is spoken in.
///
/// The voice file has one for every length. Those for short texts sound like somebody else, and a
/// sentence starts with a short chunk so that it is heard soon. So short chunks borrow the style of
/// a longer one, where the styles have stopped changing.
fn style_row(symbols: usize) -> usize {
    symbols.saturating_sub(1).clamp(STEADY_ROW, STYLE_ROWS - 1)
}

impl Speaker for Kokoro {
    fn rate(&self) -> u32 {
        RATE
    }

    fn say(
        &mut self,
        sentence: u64,
        text: &str,
        cancel: &Cancel,
        out: &mut dyn FnMut(Speech),
    ) -> Result<(), VoiceError> {
        let mut ready = Vec::new();
        for chunk in plan::chunks(text) {
            if cancel.is_cancelled(sentence) {
                return Ok(());
            }
            ready.push(prepare(&chunk, &self.language)?);
        }
        ready.retain(|chunk| !chunk.ids.is_empty());
        let Some((first, rest)) = ready.split_first() else {
            out(Speech::Timing {
                words: Vec::new(),
                length_ms: 0,
            });
            return Ok(());
        };
        let Some(sound) = self.run(sentence, &first.ids, cancel)? else {
            return Ok(());
        };
        out(timing(first, rest, &sound));
        // The cancel may have come while the timing was being handed on.
        if cancel.is_cancelled(sentence) {
            return Ok(());
        }
        out(Speech::Sound(sound));
        for chunk in rest {
            let Some(sound) = self.run(sentence, &chunk.ids, cancel)? else {
                return Ok(());
            };
            out(Speech::Sound(sound));
        }
        Ok(())
    }
}

/// Phonemes and word weights for a chunk.
fn prepare(chunk: &Text, language: &str) -> Result<Ready, VoiceError> {
    let mut phonemes = String::new();
    let mut pieces = Vec::new();
    for clause in &chunk.clauses {
        let spoken =
            espeak::phonemes(&clause.words.join(" "), language).ok_or(VoiceError::Phonemes)?;
        if !phonemes.is_empty() {
            phonemes.push(' ');
        }
        phonemes.push_str(&spoken);
        pieces.extend(plan::weigh(&clause.words, &spoken));
        if let Some(mark) = clause.mark {
            phonemes.push(mark);
            pieces.push(Piece {
                word: None,
                weight: plan::pause(mark),
            });
        }
    }
    let ids = vocab::tokens(&phonemes);
    // Cutting it would drop words without a word about it.
    if ids.len() > STYLE_ROWS {
        return Err(VoiceError::TooLong);
    }
    // The pause at the very end is the model's trailing silence, which is not counted as speech.
    if pieces.last().is_some_and(|piece| piece.word.is_none()) {
        pieces.pop();
    }
    Ok(Ready { ids, pieces })
}

/// The times of the whole sentence, judged from its first chunk: that one is measured, and the
/// rest are expected to take as long per phoneme.
fn timing(first: &Ready, rest: &[Ready], sound: &[i16]) -> Speech {
    let ms = |samples: usize| u64::try_from(samples / PER_MS).unwrap_or(u64::MAX);
    let (from, to) = audible(sound).unwrap_or((0, sound.len()));
    let (lead, tail) = (ms(from), ms(sound.len().saturating_sub(to)));
    let weight = |chunk: &Ready| chunk.pieces.iter().map(|p| p.weight).sum::<u64>();
    let (spoken, spoken_weight) = (ms(to.saturating_sub(from)), weight(first).max(1));
    let mut timed = plan::times(&first.pieces, lead, ms(to));
    let mut length_ms = ms(sound.len());
    for chunk in rest {
        let span = spoken
            .saturating_mul(weight(chunk))
            .checked_div(spoken_weight)
            .unwrap_or(0);
        let start = length_ms.saturating_add(lead);
        timed.extend(plan::times(
            &chunk.pieces,
            start,
            start.saturating_add(span),
        ));
        length_ms = start.saturating_add(span).saturating_add(tail);
    }
    Speech::Timing {
        words: timed
            .into_iter()
            .map(|(text, start_ms, end_ms)| Word {
                text,
                start_ms,
                end_ms,
            })
            .collect(),
        length_ms,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_chunk_is_spoken_in_the_same_style_as_a_longer_one() {
        assert_eq!(style_row(0), style_row(60));
        assert_eq!(style_row(8), style_row(STEADY_ROW));
        assert_eq!(style_row(200), 199);
        assert_eq!(style_row(10_000), STYLE_ROWS - 1);
    }

    fn ready(word: &str, weight: u64) -> Ready {
        Ready {
            ids: vec![1],
            pieces: vec![Piece {
                word: Some(word.to_owned()),
                weight,
            }],
        }
    }

    #[test]
    fn later_chunks_are_timed_at_the_first_ones_pace() {
        // 100 ms of silence, 400 ms of sound, 100 ms of silence.
        let mut sound = vec![0_i16; 14_400];
        for sample in sound.iter_mut().skip(2_400).take(9_600) {
            *sample = 5_000;
        }
        let speech = timing(&ready("one", 4), &[ready("two", 2)], &sound);
        assert!(
            matches!(speech, Speech::Timing { .. }),
            "timing comes first"
        );
        if let Speech::Timing { words, length_ms } = speech {
            let times: Vec<_> = words.iter().map(|w| (w.start_ms, w.end_ms)).collect();
            assert_eq!(times, [(100, 500), (700, 900)]);
            assert_eq!(length_ms, 1_000);
        }
    }
}
