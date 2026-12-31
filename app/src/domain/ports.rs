//! What the app layer needs from the outside, without saying who does it.

use std::future::Future;
use std::pin::Pin;

use super::page::{Shape, Who, Word};

/// A future behind a trait object.
pub(crate) type Later<'a> = Soon<'a, ()>;
/// The same, with something to give back.
pub(crate) type Soon<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Why speech is gone for good. A fixed code and a sentence for the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeechLost {
    /// The process could not be started at all.
    Start,
    /// The models could not be loaded.
    Models,
    /// It died three times in a minute.
    Crashes,
}

impl SpeechLost {
    pub(crate) const fn why(self) -> &'static str {
        match self {
            Self::Start => "the speech process could not be started; check --speech",
            Self::Models => {
                "the speech process could not load its models; check --models and the log"
            }
            Self::Crashes => "the speech process crashed three times in a minute",
        }
    }
}

/// What the speech process says. Times count the microphone sound the app has handed to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpeechEvent {
    Ready,
    Talking {
        at_ms: u64,
    },
    Quiet {
        at_ms: u64,
    },
    Heard {
        from_ms: u64,
        until_ms: u64,
        text: String,
        /// Speech was confident of the words.
        sure: bool,
        settled: bool,
    },
    /// Better times for the words of a sentence already on its way.
    Retimed {
        sentence: u64,
        words: Vec<Word>,
    },
    /// Real speech that no words could be made out of.
    Unclear {
        until_ms: u64,
    },
    Voice {
        sentence: u64,
        rate: u32,
        words: Vec<Word>,
        length_ms: u64,
    },
    Sound {
        sentence: u64,
        samples: Vec<i16>,
    },
    VoiceDone {
        sentence: u64,
    },
    /// A sentence, or something else, went wrong.
    Failed {
        sentence: Option<u64>,
    },
    /// The process died and is being started again. What it was making is lost.
    Restarted,
    Lost(SpeechLost),
}

/// Where speech events go.
pub(crate) trait SpeechSink: Send + Sync + 'static {
    fn speech(&self, event: SpeechEvent) -> Later<'_>;
}

/// The speech process. No call waits.
pub(crate) trait Speech: Send {
    fn speak(&mut self, sentence: u64, text: &str);
    /// Drops this sentence and every one before it.
    fn cancel(&mut self, sentence: u64);
    /// The words up to here have been used.
    fn taken(&mut self, until_ms: u64);
    fn microphone(&mut self, samples: Vec<i16>);
    /// Ends the process and takes away its socket.
    fn close(self: Box<Self>) -> Later<'static>;
}

/// The session's files.
pub(crate) trait Journal: Send {
    fn words(&mut self, who: Who, text: &str);
    fn board(&mut self, shapes: &[Shape]);
    /// A pasted image's file, kept with the board.
    fn image(&mut self, id: &str, data: &str);
    /// Why nothing is being written, if so.
    fn trouble(&self) -> Option<String>;
}

/// Something that runs for as long as the call does.
pub(crate) trait Running: Send {
    /// Stops it and takes away what it made.
    fn close(self: Box<Self>) -> Later<'static>;
}
