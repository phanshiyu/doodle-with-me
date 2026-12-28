//! The speech process's messages as the app's events.

use doodle_speech_protocol::ToApp;

use crate::domain::page::Word;
use crate::domain::ports::SpeechEvent;

/// `base_ms` is the microphone sound that came before this process was listening.
pub(super) fn event(message: ToApp, base_ms: u64) -> Option<SpeechEvent> {
    let ours = |at_ms: u64| at_ms.saturating_add(base_ms);
    Some(match message {
        ToApp::Ready { ears, words, voice } => {
            tracing::info!(ears, words, voice, "speech is ready");
            SpeechEvent::Ready
        }
        ToApp::Talking { at_ms } => SpeechEvent::Talking { at_ms: ours(at_ms) },
        ToApp::Quiet { at_ms } => SpeechEvent::Quiet { at_ms: ours(at_ms) },
        ToApp::Heard {
            from_ms,
            until_ms,
            text,
            settled,
            sure,
        } => SpeechEvent::Heard {
            from_ms: ours(from_ms),
            until_ms: ours(until_ms),
            text,
            sure,
            settled,
        },
        ToApp::Unclear { until_ms } => SpeechEvent::Unclear {
            until_ms: ours(until_ms),
        },
        ToApp::Retimed {
            sentence, words, ..
        } => SpeechEvent::Retimed {
            sentence,
            words: words
                .into_iter()
                .map(|word| Word {
                    text: word.text,
                    start_ms: word.start_ms,
                    end_ms: word.end_ms,
                })
                .collect(),
        },
        ToApp::Voice {
            sentence,
            rate,
            words,
            length_ms,
        } => SpeechEvent::Voice {
            sentence,
            rate,
            words: words
                .into_iter()
                .map(|word| Word {
                    text: word.text,
                    start_ms: word.start_ms,
                    end_ms: word.end_ms,
                })
                .collect(),
            length_ms,
        },
        ToApp::VoiceDone { sentence } => SpeechEvent::VoiceDone { sentence },
        ToApp::Cancelled { .. } => return None,
        ToApp::Failed { what, sentence } => {
            tracing::warn!(what, "speech failed at something");
            SpeechEvent::Failed { sentence }
        }
    })
}
