//! An adapter for tests: every word is 100 ms of a flat tone at 8 kHz.

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use doodle_speech_protocol::Word;

use super::{Cancel, Speaker, Speech, VoiceError};

pub(crate) const RATE: u32 = 8_000;
const WORD_SAMPLES: usize = 800;

#[derive(Debug)]
pub(crate) struct FakeSpeaker {
    /// How long "making" each word takes, so there is something to stop.
    pub(crate) per_word: Duration,
}

impl Speaker for FakeSpeaker {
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
        let (stop, stopped) = channel();
        let wanted = cancel.begin(
            sentence,
            Box::new(move || {
                // Nobody listens once the sentence is done.
                if stop.send(()).is_err() {
                    tracing::debug!("the sentence had ended");
                }
            }),
        );
        if !wanted {
            return Ok(());
        }
        let words: Vec<&str> = text
            .split_whitespace()
            .map(|w| w.trim_end_matches([',', '.']))
            .filter(|w| !w.is_empty())
            .collect();
        let times = words.iter().zip(0_u64..).map(|(word, at)| Word {
            text: (*word).to_owned(),
            start_ms: at.saturating_mul(100),
            end_ms: at.saturating_add(1).saturating_mul(100),
        });
        let count = u64::try_from(words.len()).unwrap_or(u64::MAX);
        let takes = self
            .per_word
            .saturating_mul(u32::try_from(words.len()).unwrap_or(u32::MAX));
        if stopped.recv_timeout(takes) == Err(RecvTimeoutError::Timeout) {
            out(Speech::Timing {
                words: times.collect(),
                length_ms: count.saturating_mul(100),
            });
            for _ in &words {
                if cancel.is_cancelled(sentence) {
                    break;
                }
                out(Speech::Sound(vec![1_000; WORD_SAMPLES]));
            }
        }
        cancel.end();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fake_passes_the_suite() {
        super::super::suite::check(&mut FakeSpeaker {
            per_word: Duration::from_millis(20),
        });
    }
}
