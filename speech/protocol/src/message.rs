//! The JSON messages, tagged by `type`.

use serde::{Deserialize, Serialize};

use crate::Frame;

/// What the app asks of the speech process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ToSpeech {
    /// Make this sentence. Sentences are made in order.
    Speak { sentence: u64, text: String },
    /// Drop this sentence and every one before it.
    Cancel { sentence: u64 },
    /// The words up to here have been used.
    Taken { until_ms: u64 },
}

/// What the speech process tells the app.
///
/// Times in milliseconds count microphone sound received since the connection opened, except
/// inside `voice`, where they count from the start of the sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ToApp {
    /// The models are loaded, with the name of each.
    Ready {
        ears: String,
        words: String,
        voice: String,
    },
    /// Somebody started to talk.
    Talking { at_ms: u64 },
    /// Nobody has talked for a moment; `at_ms` is where the speech ended.
    Quiet { at_ms: u64 },
    /// The words since the last `taken`.
    Heard {
        from_ms: u64,
        until_ms: u64,
        text: String,
        /// The recogniser was confident of the words.
        sure: bool,
        /// The words were heard after the speaker went quiet and will not change.
        settled: bool,
    },
    /// There was real speech up to here, and no model could make out a word of it. Comes after
    /// the settled `heard` that was empty.
    Unclear { until_ms: u64 },
    /// The times of a sentence already announced, better than the first ones.
    Retimed {
        sentence: u64,
        words: Vec<Word>,
        length_ms: u64,
    },
    /// The words of a sentence and their estimated times. Comes before its first sound.
    Voice {
        sentence: u64,
        /// Samples per second of the sound that follows.
        rate: u32,
        words: Vec<Word>,
        length_ms: u64,
    },
    /// All the sound of the sentence has been sent.
    VoiceDone { sentence: u64 },
    /// No sound of this sentence or an earlier one follows.
    Cancelled { sentence: u64 },
    /// Something went wrong. `what` is a fixed code.
    Failed {
        what: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sentence: Option<u64>,
    },
}

/// One word of a sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Word {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// A message that could not be written or understood. It names no content, so it can be logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a message of this protocol")]
pub struct MessageError;

impl ToSpeech {
    /// The message in a message frame.
    ///
    /// # Errors
    ///
    /// When the bytes are not one of these messages.
    pub fn parse(json: &[u8]) -> Result<Self, MessageError> {
        serde_json::from_slice(json).map_err(|_| MessageError)
    }

    /// The frame that carries the message.
    ///
    /// # Errors
    ///
    /// When it cannot be written as JSON.
    pub fn frame(&self) -> Result<Frame, MessageError> {
        serde_json::to_vec(self)
            .map(Frame::Message)
            .map_err(|_| MessageError)
    }
}

impl ToApp {
    /// The message in a message frame.
    ///
    /// # Errors
    ///
    /// When the bytes are not one of these messages.
    pub fn parse(json: &[u8]) -> Result<Self, MessageError> {
        serde_json::from_slice(json).map_err(|_| MessageError)
    }

    /// The frame that carries the message.
    ///
    /// # Errors
    ///
    /// When it cannot be written as JSON.
    pub fn frame(&self) -> Result<Frame, MessageError> {
        serde_json::to_vec(self)
            .map(Frame::Message)
            .map_err(|_| MessageError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same file the app's tests read.
    const EXAMPLES: &str = include_str!("../examples.json");

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Examples {
        to_speech: Vec<serde_json::Value>,
        to_app: Vec<serde_json::Value>,
    }

    fn round_trips<T: Serialize + for<'a> Deserialize<'a>>(examples: &[serde_json::Value]) {
        for example in examples {
            let parsed = serde_json::from_value::<T>(example.clone()).ok();
            let written = parsed.and_then(|message| serde_json::to_value(message).ok());
            assert_eq!(written.as_ref(), Some(example));
        }
    }

    #[test]
    fn every_example_message_is_read_and_written_as_it_stands() {
        let examples = serde_json::from_str::<Examples>(EXAMPLES);
        assert!(examples.is_ok());
        if let Ok(examples) = examples {
            assert_eq!(examples.to_speech.len(), 3);
            assert_eq!(examples.to_app.len(), 11);
            round_trips::<ToSpeech>(&examples.to_speech);
            round_trips::<ToApp>(&examples.to_app);
        }
    }

    #[test]
    fn what_is_not_a_message_is_refused() {
        for json in [
            "",
            "{}",
            "[]",
            r#"{"type":"shout"}"#,
            r#"{"type":"cancel"}"#,
            r#"{"type":"cancel","sentence":-1}"#,
            r#"{"type":"taken","until_ms":1,"more":2}"#,
        ] {
            assert_eq!(ToSpeech::parse(json.as_bytes()), Err(MessageError));
        }
    }
}
