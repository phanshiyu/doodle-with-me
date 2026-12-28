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
