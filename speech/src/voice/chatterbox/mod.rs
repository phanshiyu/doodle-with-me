//! Chatterbox Turbo behind the [`Speaker`] interface: a small language model writes speech tokens
//! from the text, and a decoder makes sound of them in the one voice the program carries.
//!
//! Sound starts early: the decoder runs on the first second or so of tokens while the model writes
//! the rest, and then again on more and more of them, each time fading into what was already sent.
//! A short sentence is written whole first, because that is where the model is weakest: when it
//! comes out far too short or too long for its words, or in a voice much deeper or higher than
//! usual, it is written again with another seed.

mod gpt2;
mod join;
mod json;
#[cfg(test)]
mod measure;
mod model;
mod pitch;
mod sample;
mod speaker;
mod timing;

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Instant;

use ort::environment::Environment;
use ort::session::RunOptions;

use gpt2::Gpt2;
pub(in crate::voice) use gpt2::MARKS;
use join::Joiner;
use model::{Decoder, Writer};
use speaker::Voice;

use super::{Cancel, Speaker, Speech, VoiceError};
use crate::sound::from_float;

/// The model's output rate.
const RATE: u32 = 24_000;
/// One speech token is this much sound.
const TOKEN_MS: u64 = 40;
/// Tokens to have before the first decoding, and how many more before the next.
const FIRST_TOKENS: usize = 30;
const MORE_TOKENS: usize = 25;
/// Sentences of this many words or fewer are written whole and checked.
const SHORT_WORDS: usize = 4;
/// How often a short sentence that came out wrong is written again.
const TRIES: u64 = 3;
/// The limit on speech tokens: a start, and so much a word and a mark. It never rambles on.
const LIMIT_START: usize = 40;
const LIMIT_A_WORD: usize = 22;
const LIMIT_A_MARK: usize = 40;
const LIMIT: usize = 1_000;
/// The middle pitch of the voice we ship, over its longer sentences. See docs/evals.md.
const USUAL_HERTZ: f32 = 203.0;
/// How many semitones a short sentence may be under and over it. Every try costs more than a
/// second, so the line above is drawn where only the worst are tried again.
const DEEPER: f32 = 3.0;
const HIGHER: f32 = 7.0;

/// The loaded model and voice.
pub(super) struct Chatterbox {
    writer: Writer,
    decoder: Decoder,
    voice: Voice,
    gpt2: Gpt2,
    /// Every sentence is written whole before any of it is decoded.
    held_back: bool,
}

impl std::fmt::Debug for Chatterbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Chatterbox").finish_non_exhaustive()
    }
}

/// The model files.
#[derive(Debug)]
pub(super) struct Files<'a> {
    pub(super) language: &'a Path,
    pub(super) embed: &'a Path,
    pub(super) decoder: &'a Path,
    pub(super) tokenizer: &'a Path,
}

/// What a sentence is made of.
struct Sentence {
    ids: Vec<i64>,
    words: usize,
    marks: usize,
    /// The same sentence gets the same tokens every time. The decoder still adds noise of its own.
    seed: u64,
    limit: usize,
}

/// Options that can stop both models' runs.
struct Stop {
    writer: Arc<RunOptions>,
    decoder: Arc<RunOptions>,
}

impl Chatterbox {
    /// Loads the model, and says a few words so the first sentence does not pay for set-up.
    pub(super) fn load(runtime: &Environment, files: &Files<'_>) -> Result<Self, VoiceError> {
        let broken = |why: &str| VoiceError::Load(why.to_owned());
        let gpt2 = std::fs::read_to_string(files.tokenizer)
            .ok()
            .and_then(|text| Gpt2::read(&text))
            .ok_or_else(|| broken("the tokenizer cannot be read"))?;
        let mut speaker = Self {
            writer: Writer::load(runtime, files.language, files.embed)?,
            decoder: Decoder::load(runtime, files.decoder)?,
            voice: Voice::heart().ok_or_else(|| broken("the voice is damaged"))?,
            gpt2,
            held_back: false,
        };
        speaker.say(0, "Hello.", &Cancel::default(), &mut |_| {})?;
        Ok(speaker)
    }

    fn sentence(&self, text: &str) -> Sentence {
        let marks = MARKS
            .iter()
            .map(|(mark, _)| text.matches(mark).count())
            .sum::<usize>();
        let words = timing::words(text, 1).len();
        let limit = LIMIT_A_WORD
            .saturating_mul(words)
            .saturating_add(LIMIT_A_MARK.saturating_mul(marks))
            .saturating_add(LIMIT_START)
            .min(LIMIT);
        // FNV-1a over the text.
        let seed = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        Sentence {
            ids: self.gpt2.encode(text),
            words,
            marks,
            seed,
            limit,
        }
    }

    /// A sentence written whole and then decoded. It is written again while it does not fit its
    /// words or, when short, while its pitch strays; the best try is the one handed back.
    fn whole(
        &mut self,
        sentence: &Sentence,
        stop: &Stop,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Vec<i64>, Vec<f32>), VoiceError> {
        // The best try that fits its words, by how far its pitch strays, and failing that the one
        // nearest the usual length, which is decoded only if nothing fits.
        let mut fitting: Option<(f32, Vec<i64>, Vec<f32>)> = None;
        let mut misfit: Vec<i64> = Vec::new();
        for attempt in 0..TRIES {
            let mut tokens = Vec::new();
            let seed = sentence.seed.wrapping_add(attempt);
            self.writer.write(
                &self.voice,
                &sentence.ids,
                seed,
                sentence.limit,
                &stop.writer,
                &mut |token| {
                    tokens.push(token);
                    !cancelled()
                },
            )?;
            if cancelled() {
                return Ok((tokens, Vec::new()));
            }
            if plausible(tokens.len(), sentence.words, sentence.marks) {
                let sound = self.decoder.sound(&self.voice, &tokens, &stop.decoder)?;
                let off = if sentence.words <= SHORT_WORDS {
                    pitch::median(&sound).map_or(0.0, strays)
                } else {
                    0.0
                };
                if fitting.as_ref().is_none_or(|best| off < best.0) {
                    fitting = Some((off, tokens, sound));
                }
                if off <= 0.0 {
                    break;
                }
            } else if misfit.is_empty()
                || distance(tokens.len(), sentence) < distance(misfit.len(), sentence)
            {
                misfit = tokens;
            }
            tracing::info!(attempt, "a short sentence came out wrong");
        }
        if let Some((_, tokens, sound)) = fitting {
            return Ok((tokens, sound));
        }
        let sound = self.decoder.sound(&self.voice, &misfit, &stop.decoder)?;
        Ok((misfit, sound))
    }

    /// Writes and decodes at once, handing on the sound as it grows.
    fn flowing(
        &mut self,
        sentence: &Sentence,
        text: &str,
        stop: &Stop,
        cancelled: &(dyn Fn() -> bool + Sync),
        out: &mut dyn FnMut(Speech),
    ) -> Result<(), VoiceError> {
        let Self {
            writer,
            decoder,
            voice,
            ..
        } = self;
        let voice: &Voice = voice;
        let (send, written) = channel();
        std::thread::scope(|scope| {
            let writing = scope.spawn(move || {
                writer.write(
                    voice,
                    &sentence.ids,
                    sentence.seed,
                    sentence.limit,
                    &stop.writer,
                    &mut |token| send.send(token).is_ok() && !cancelled(),
                )
            });
            let mut tokens: Vec<i64> = Vec::new();
            let mut joiner = Joiner::default();
            let mut next = FIRST_TOKENS;
            let mut timed = false;
            let mut done = false;
            let mut result = Ok(());
            while !done {
                match written.recv() {
                    Ok(token) => tokens.push(token),
                    Err(_) => done = true,
                }
                while let Ok(token) = written.try_recv() {
                    tokens.push(token);
                }
                if cancelled() {
                    break;
                }
                if !done && tokens.len() < next {
                    continue;
                }
                let sound = match decoder.sound(voice, &tokens, &stop.decoder) {
                    Ok(sound) => sound,
                    Err(error) => {
                        result = Err(error);
                        break;
                    }
                };
                next = tokens.len().saturating_add(MORE_TOKENS);
                let new = joiner.take(&sound, done);
                if cancelled() {
                    break;
                }
                if !timed {
                    timed = true;
                    let length_ms = length(text, tokens.len(), done);
                    out(Speech::Timing {
                        words: timing::words(text, length_ms),
                        length_ms,
                    });
                }
                if cancelled() {
                    break;
                }
                out(Speech::Sound(from_float(&new)));
                // Now the length is known to the token.
                if done && !cancelled() {
                    let length_ms = length(text, tokens.len(), true);
                    out(Speech::Retimed {
                        words: timing::words(text, length_ms),
                        length_ms,
                    });
                }
            }
            // The writer sees the dropped channel and ends.
            drop(written);
            let wrote = writing.join().unwrap_or(Err(VoiceError::Run));
            result.and(wrote)
        })
    }
}

/// By how many semitones a pitch is outside what is let through: none when it is inside.
fn strays(hertz: f32) -> f32 {
    let allowed = if hertz < USUAL_HERTZ { DEEPER } else { HIGHER };
    (pitch::semitones(hertz, USUAL_HERTZ) - allowed).max(0.0)
}

/// The length of the sound, exact once every token is written.
fn length(text: &str, tokens: usize, all: bool) -> u64 {
    let written = u64::try_from(tokens)
        .unwrap_or(u64::MAX)
        .saturating_mul(TOKEN_MS);
    if all {
        written
    } else {
        written.max(timing::guess_ms(text))
    }
}

/// Whether so many tokens can be these words: between a fifth of a second and a second each, with
/// room for marks.
const fn plausible(tokens: usize, words: usize, marks: usize) -> bool {
    let least = words.saturating_mul(5);
    let most = words
        .saturating_mul(25)
        .saturating_add(marks.saturating_mul(LIMIT_A_MARK))
        .saturating_add(30);
    tokens >= least && tokens <= most
}

/// How far from the usual length, about 11 tokens a word.
const fn distance(tokens: usize, sentence: &Sentence) -> usize {
    tokens.abs_diff(
        sentence
            .words
            .saturating_mul(11)
            .saturating_add(sentence.marks.saturating_mul(20))
            .saturating_add(10),
    )
}

impl Speaker for Chatterbox {
    fn rate(&self) -> u32 {
        RATE
    }

    fn hold_back(&mut self) {
        self.held_back = true;
    }

    fn say(
        &mut self,
        number: u64,
        text: &str,
        cancel: &Cancel,
        out: &mut dyn FnMut(Speech),
    ) -> Result<(), VoiceError> {
        let sentence = self.sentence(text);
        if sentence.words == 0 && sentence.marks == 0 {
            out(Speech::Timing {
                words: Vec::new(),
                length_ms: 0,
            });
            return Ok(());
        }
        let started = Instant::now();
        let failed = |_: ort::Error| VoiceError::Run;
        let stop = Stop {
            writer: Arc::new(RunOptions::new().map_err(failed)?),
            decoder: Arc::new(RunOptions::new().map_err(failed)?),
        };
        let (writer, decoder) = (Arc::clone(&stop.writer), Arc::clone(&stop.decoder));
        let halt = move || {
            for options in [&writer, &decoder] {
                if options.terminate().is_err() {
                    // The run then finishes and its sound is dropped, which is only slower.
                    tracing::warn!("a model run could not be stopped");
                }
            }
        };
        if !cancel.begin(number, Box::new(halt)) {
            return Ok(());
        }
        let cancelled = || cancel.is_cancelled(number);
        let made = if sentence.words <= SHORT_WORDS || self.held_back {
            self.whole(&sentence, &stop, &cancelled)
                .map(|(tokens, sound)| {
                    let length_ms = length(text, tokens.len(), true);
                    if !cancelled() {
                        out(Speech::Timing {
                            words: timing::words(text, length_ms),
                            length_ms,
                        });
                    }
                    if !cancelled() {
                        out(Speech::Sound(from_float(&sound)));
                    }
                })
        } else {
            self.flowing(&sentence, text, &stop, &cancelled, out)
        };
        cancel.end();
        // A stopped run comes back as an error, which is not a fault.
        if cancelled() {
            return Ok(());
        }
        tracing::debug!(ms = started.elapsed().as_millis(), "sentence synthesised");
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_may_rise_further_than_it_may_sink() {
        assert!(strays(USUAL_HERTZ) <= 0.0);
        assert!(strays(280.0) <= 0.0, "about five and a half semitones up");
        assert!(strays(165.0) > 0.0, "three and a half down");
        assert!(strays(320.0) > 0.0, "eight up");
    }

    #[test]
    fn a_length_far_from_its_words_is_not_believed() {
        assert!(plausible(22, 2, 0));
        assert!(!plausible(5, 2, 0), "words were skipped");
        assert!(!plausible(120, 2, 0), "it rambled");
        assert!(plausible(100, 2, 2), "marks take room");
    }
}
