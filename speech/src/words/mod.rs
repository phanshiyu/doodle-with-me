//! Sound to text. Each model is an adapter behind [`Recogniser`].

#[cfg(test)]
pub(crate) mod fake;
mod fft;
mod parakeet;
mod sensevoice;
mod text;

use std::collections::BTreeMap;
use std::path::PathBuf;

/// The runtime the model adapters share.
pub(crate) use ort::environment::Environment as Runtime;

/// What was heard.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Heard {
    pub(crate) text: String,
    /// The model was confident of the words.
    pub(crate) sure: bool,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum WordsError {
    #[error("there is no recogniser adapter called {0}")]
    UnknownAdapter(String),
    #[error("the recogniser is not given its {0} file")]
    NoFile(&'static str),
    #[error("the recogniser did not load: {0}")]
    Load(String),
    #[error("the recogniser could not run")]
    Run,
    #[error("the recogniser cannot read that much sound at once")]
    TooLong,
}

/// A loaded speech to text model.
pub(crate) trait Recogniser: Send {
    /// The words in 16 kHz sound, the rate the protocol carries. Silence has no words.
    fn transcribe(&mut self, samples: &[i16]) -> Result<Heard, WordsError>;
}

/// ONNX Runtime, which allows one environment in a process. The voice needs it too, and `main`
/// hands it over: no component below both engines may use `ort`.
pub(crate) fn runtime() -> Result<Runtime, WordsError> {
    ort::init()
        .build()
        .map_err(|error| WordsError::Load(error.to_string()))
}

pub(crate) fn load(
    runtime: &Runtime,
    adapter: &str,
    files: &BTreeMap<String, PathBuf>,
) -> Result<Box<dyn Recogniser>, WordsError> {
    let file = |key: &'static str| files.get(key).ok_or(WordsError::NoFile(key));
    match adapter {
        "sensevoice" => Ok(Box::new(sensevoice::SenseVoice::load(
            runtime,
            file("model")?,
            file("tokens")?,
        )?)),
        "parakeet" => Ok(Box::new(parakeet::Parakeet::load(
            runtime,
            &parakeet::Files {
                encoder: file("encoder")?,
                decoder: file("decoder")?,
                joiner: file("joiner")?,
                tokens: file("tokens")?,
            },
        )?)),
        other => Err(WordsError::UnknownAdapter(other.to_owned())),
    }
}

/// Speech of at least this long that gave no words is worth a second try.
pub(crate) const WORTH_ANOTHER_MS: u64 = 250;
/// Longer sound that gives no words is not a short answer somebody is waiting to have heard.
const MOST_AGAIN: usize = 16_000 * 10;
/// The quiet between the two copies of the sound.
const BETWEEN: usize = 3_200;
/// The most words taken from the other model: it makes up sentences out of noise, not answers.
const MOST_OTHER_WORDS: usize = 3;

/// A reading of `samples`. When they held `spoken_ms` of real speech, enough to be a short answer,
/// and the first model found nothing, it is tried again.
pub(crate) fn read(
    first: &mut dyn Recogniser,
    other: Option<&mut (dyn Recogniser + 'static)>,
    samples: &[i16],
    spoken_ms: u64,
) -> Result<Heard, WordsError> {
    let heard = first.transcribe(samples)?;
    if spoken_ms < WORTH_ANOTHER_MS || !heard.text.is_empty() {
        return Ok(heard);
    }
    again(first, other, samples)
}

/// Tries again with speech the first reading found no words in: first the same sound twice in a
/// row, keeping one of the two, then the other model, whose answer counts only if it is short.
/// Measured with `scripts/eval words`; see docs/evals.md.
fn again(
    first: &mut dyn Recogniser,
    other: Option<&mut (dyn Recogniser + 'static)>,
    samples: &[i16],
) -> Result<Heard, WordsError> {
    if samples.len() > MOST_AGAIN {
        return Ok(Heard::default());
    }
    let mut twice = samples.to_vec();
    twice.resize(twice.len().saturating_add(BETWEEN), 0);
    twice.extend_from_slice(samples);
    let mut heard = first.transcribe(&twice)?;
    let said: Vec<&str> = heard.text.split_whitespace().collect();
    heard.text = said
        .iter()
        .take(said.len().div_ceil(2))
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if !heard.text.is_empty() {
        return Ok(heard);
    }
    let Some(other) = other else {
        return Ok(Heard::default());
    };
    let heard = other.transcribe(samples)?;
    let short = heard.text.split_whitespace().count() <= MOST_OTHER_WORDS;
    Ok(if short { heard } else { Heard::default() })
}

#[cfg(test)]
mod again_tests {
    use super::*;

    /// Says `text` once it is given more than `from` samples.
    struct Says {
        text: &'static str,
        from: usize,
    }

    impl Recogniser for Says {
        fn transcribe(&mut self, samples: &[i16]) -> Result<Heard, WordsError> {
            let text = if samples.len() > self.from {
                self.text
            } else {
                ""
            };
            Ok(Heard {
                text: text.to_owned(),
                sure: true,
            })
        }
    }

    fn tried(first: &mut Says, other: Option<&'static str>) -> Option<String> {
        let mut other = other.map(|text| Says { text, from: 0 });
        let other = other.as_mut().map(|o| o as &mut dyn Recogniser);
        again(first, other, &[0; 100]).ok().map(|heard| heard.text)
    }

    #[test]
    fn one_of_the_two_is_kept() {
        let mut first = Says {
            text: "Yes. Yes.",
            from: 100,
        };
        assert_eq!(tried(&mut first, None).as_deref(), Some("Yes."));
    }

    #[test]
    fn the_other_model_is_believed_only_when_it_says_little() {
        let silent = || Says {
            text: "never",
            from: usize::MAX,
        };
        assert_eq!(
            tried(&mut silent(), Some("Hold on.")).as_deref(),
            Some("Hold on.")
        );
        assert_eq!(
            tried(&mut silent(), Some("I was telling you that.")).as_deref(),
            Some("")
        );
        assert_eq!(tried(&mut silent(), None).as_deref(), Some(""));
    }
}

/// What every adapter has to do.
#[cfg(test)]
pub(crate) mod suite {
    use super::Recogniser;

    /// `speech` is 16 kHz sound saying words that include `word`.
    pub(crate) fn check(words: &mut dyn Recogniser, speech: &[i16], word: &str) {
        for silence in [0, 100, 16_000] {
            let heard = words.transcribe(&vec![0; silence]);
            assert_eq!(heard.ok().map(|h| h.text), Some(String::new()));
        }
        let first = words.transcribe(speech).ok();
        let text = first.as_ref().map(|h| h.text.to_lowercase());
        assert!(
            text.is_some_and(|t| t.contains(word)),
            "the words are heard: {first:?}"
        );
        assert_eq!(
            words.transcribe(speech).ok(),
            first,
            "and heard the same again"
        );
    }
}
