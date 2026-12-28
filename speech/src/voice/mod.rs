//! Text to sound. Each model is an adapter behind [`Speaker`].

mod cancel;
mod chatterbox;
#[cfg(test)]
pub(crate) mod fake;
mod kokoro;
mod remember;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) use cancel::Cancel;
use doodle_speech_protocol::Word;
use ort::environment::Environment;
pub(crate) use remember::OPENERS;

use crate::sound;

#[derive(Debug, thiserror::Error)]
pub(crate) enum VoiceError {
    #[error("there is no voice adapter called {0}")]
    UnknownAdapter(String),
    #[error("the voice is not given its {0}")]
    Missing(&'static str),
    #[error("the voice did not load: {0}")]
    Load(String),
    #[error("espeak-ng could not be run")]
    Phonemes,
    #[error("the voice could not run")]
    Run,
    #[error("the text is too long for the voice to say")]
    TooLong,
    #[error("what was said cannot be written: {0}")]
    Record(std::io::Error),
}

/// What a sentence becomes, in the order it is produced.
#[derive(Debug)]
pub(crate) enum Speech {
    /// The words and their estimated times. Comes first.
    Timing { words: Vec<Word>, length_ms: u64 },
    /// The next stretch of sound, at [`Speaker::rate`].
    Sound(Vec<i16>),
    /// The times again, now that the length is known. A voice that guessed at first sends it.
    Retimed { words: Vec<Word>, length_ms: u64 },
}

/// A loaded text to speech model with one voice.
pub(crate) trait Speaker: Send {
    /// Samples per second of the sound it makes.
    fn rate(&self) -> u32;

    /// Whether short sentences made once come at once the next time.
    fn remembers(&self) -> bool {
        false
    }

    /// Hands on no sound until the whole sentence is made, for a computer too slow to keep up:
    /// a sentence that starts late is better than one that breaks up in the middle.
    fn hold_back(&mut self) {}

    /// Makes one sentence, handing on each part as soon as it exists. Returns early, with nothing
    /// more handed on, once the sentence is cancelled.
    fn say(
        &mut self,
        sentence: u64,
        text: &str,
        cancel: &Cancel,
        out: &mut dyn FnMut(Speech),
    ) -> Result<(), VoiceError>;
}

pub(crate) fn load(
    runtime: &Environment,
    adapter: &str,
    files: &BTreeMap<String, PathBuf>,
    settings: &BTreeMap<String, String>,
) -> Result<Box<dyn Speaker>, VoiceError> {
    let file = |key: &'static str| files.get(key).ok_or(VoiceError::Missing(key));
    let voice: Result<Box<dyn Speaker>, VoiceError> = match adapter {
        "kokoro" => Ok(Box::new(kokoro::Kokoro::load(
            runtime,
            file("model")?,
            file("voice")?,
            settings
                .get("language")
                .ok_or(VoiceError::Missing("language setting"))?,
        )?)),
        "chatterbox" => Ok(Box::new(chatterbox::Chatterbox::load(
            runtime,
            &chatterbox::Files {
                language: file("language")?,
                embed: file("embed")?,
                decoder: file("decoder")?,
                tokenizer: file("tokenizer")?,
            },
        )?)),
        other => Err(VoiceError::UnknownAdapter(other.to_owned())),
    };
    Ok(Box::new(remember::Remembering::new(voice?)))
}

/// How many times faster than it is spoken one short sentence is made.
pub(crate) fn pace(speaker: &mut dyn Speaker) -> Result<f64, VoiceError> {
    let started = std::time::Instant::now();
    let mut samples = 0_usize;
    speaker.say(
        1,
        "Good, let us look at that.",
        &Cancel::default(),
        &mut |part| {
            if let Speech::Sound(sound) = part {
                samples = samples.saturating_add(sound.len());
            }
        },
    )?;
    let length = f64::from(u32::try_from(samples).unwrap_or(u32::MAX)) / f64::from(speaker.rate());
    Ok(length / started.elapsed().as_secs_f64().max(f64::EPSILON))
}

/// Says `text` into a WAV file, so that `doodle-with-me check` can play it.
pub(crate) fn record(speaker: &mut dyn Speaker, text: &str, file: &Path) -> Result<(), VoiceError> {
    let mut samples = Vec::new();
    speaker.say(1, text, &Cancel::default(), &mut |part| {
        if let Speech::Sound(sound) = part {
            samples.extend(sound);
        }
    })?;
    std::fs::write(file, sound::wav(speaker.rate(), &samples)).map_err(VoiceError::Record)
}

/// The text without the marks a voice may act out, for one that would read them aloud.
pub(crate) fn without_marks(text: &str) -> String {
    chatterbox::MARKS
        .iter()
        .fold(text.to_owned(), |text, (mark, _)| text.replace(mark, " "))
}

/// What every adapter has to do.
#[cfg(test)]
pub(crate) mod suite {
    use std::sync::Arc;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::time::{Duration, Instant};

    use super::{Cancel, Speaker, Speech};

    const LONG: &str = "This is a long sentence that goes on and on, with many words in it, \
        so that making it takes a while and can be stopped half way, which is the point.";

    fn say(voice: &mut dyn Speaker, sentence: u64, text: &str, cancel: &Cancel) -> Vec<Speech> {
        let mut all = Vec::new();
        let made = voice.say(sentence, text, cancel, &mut |part| all.push(part));
        assert!(made.is_ok(), "{made:?}");
        all
    }

    pub(crate) fn check(voice: &mut dyn Speaker) {
        assert!(voice.rate() >= 8_000);
        timing_comes_first_and_fits(voice);
        nothing_follows_a_cancel(voice);
        cancelling_from_another_thread_is_quick(voice);
        let nothing = say(voice, 9, " ... ", &Cancel::default());
        assert!(
            matches!(nothing.as_slice(), [Speech::Timing { words, length_ms: 0 }] if words.is_empty()),
            "nothing to say is said so: {nothing:?}"
        );
    }

    fn timing_comes_first_and_fits(voice: &mut dyn Speaker) {
        let parts = say(voice, 1, "Put the queue here, please.", &Cancel::default());
        assert!(matches!(parts.first(), Some(Speech::Timing { .. })));
        assert!(
            parts
                .iter()
                .skip(1)
                .all(|p| !matches!(p, Speech::Timing { .. }))
        );
        assert!(parts.len() > 1, "there is sound");
        if let Some(Speech::Timing { words, length_ms }) = parts.first() {
            let said: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
            assert_eq!(said, ["Put", "the", "queue", "here", "please"]);
            let times: Vec<u64> = words.iter().flat_map(|w| [w.start_ms, w.end_ms]).collect();
            assert!(
                times.is_sorted() && times.last() <= Some(length_ms),
                "{times:?}"
            );
        }
    }

    fn nothing_follows_a_cancel(voice: &mut dyn Speaker) {
        let cancel = Cancel::default();
        cancel.through(2);
        assert!(say(voice, 2, LONG, &cancel).is_empty());
        let mut parts = 0;
        let made = voice.say(3, LONG, &cancel, &mut |_| {
            parts = 1_u32.saturating_add(parts);
            cancel.through(3);
        });
        assert!(made.is_ok());
        assert_eq!(parts, 1, "cancelled after the first part");
    }

    fn cancelling_from_another_thread_is_quick(voice: &mut dyn Speaker) {
        let cancel = Arc::new(Cancel::default());
        let other = Arc::clone(&cancel);
        let (start, started) = channel::<()>();
        let helper = std::thread::spawn(move || {
            // Waits a moment, so the model is in the middle of its work.
            let waited = started.recv_timeout(Duration::from_millis(100));
            assert_eq!(waited, Err(RecvTimeoutError::Timeout));
            other.through(4);
            Instant::now()
        });
        let made = voice.say(4, LONG, &cancel, &mut |_| {});
        let returned = Instant::now();
        drop(start);
        assert!(made.is_ok(), "{made:?}");
        let cancelled = helper.join();
        assert!(
            cancelled
                .is_ok_and(|at| returned.saturating_duration_since(at) < Duration::from_millis(50))
        );
    }
}
