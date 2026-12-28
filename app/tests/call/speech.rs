//! A speech process that hears by number: a frame whose first sample is `1000 + n` is somebody
//! saying phrase `n`, and silence ends it. It speaks in silence too.

use std::io::Write;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;

use doodle_speech_protocol::{Frame, ToApp, ToSpeech, Word, read_frame};

/// What the person can say in a test.
pub(crate) const PHRASES: &[&str] = &[
    "Add a queue.",
    "mm-hm",
    "No, not there.",
    "Stop that.",
    "Only for you.",
    "Only for them.",
];
/// First heard as a word that stops the agent, and then as nothing at all.
pub(crate) const FADES: usize = 98;
/// Hearing this number, the process dies.
pub(crate) const CRASH: usize = 99;
/// The first sample of a frame of phrase 0.
pub(crate) const FIRST: i16 = 1_000;

/// How long the person is quiet before this says so.
const QUIET_MS: u64 = 200;
const PARTIAL_MS: u64 = 300;
/// How long each word of a sentence takes.
pub(crate) const WORD_MS: u64 = 100;

#[derive(Default)]
struct Hearing {
    at_ms: u64,
    /// The phrase, where it began, where it was last heard, and when it was last read.
    said: Option<(usize, u64, u64, u64)>,
}

fn send(socket: &mut UnixStream, frame: &Frame) -> bool {
    frame.write(socket).is_ok() && socket.flush().is_ok()
}

fn tell(socket: &mut UnixStream, message: &ToApp) -> bool {
    message.frame().is_ok_and(|frame| send(socket, &frame))
}

fn heard(n: usize, from_ms: u64, until_ms: u64, settled: bool) -> ToApp {
    ToApp::Heard {
        from_ms,
        until_ms,
        text: match n {
            FADES if settled => "",
            FADES => "Stop",
            _ => PHRASES.get(n).copied().unwrap_or(""),
        }
        .to_owned(),
        sure: true,
        settled,
    }
}

impl Hearing {
    fn take(&mut self, socket: &mut UnixStream, samples: &[i16]) {
        let phrase = samples
            .first()
            .and_then(|first| usize::try_from(first.saturating_sub(FIRST)).ok())
            .filter(|_| samples.first().is_some_and(|first| *first >= FIRST));
        let before = self.at_ms;
        let samples = u64::try_from(samples.len()).unwrap_or(0);
        self.at_ms = before.saturating_add(samples / 16);
        // Not one that has only just started, or the same words would end it too.
        if phrase == Some(CRASH) && self.at_ms > 300 {
            // The socket closes, which is all the app sees of a crash.
            socket.shutdown(Shutdown::Both).ok();
        }
        match (phrase, &mut self.said) {
            (Some(n), None) => {
                self.said = Some((n, before, self.at_ms, before));
                tell(socket, &ToApp::Talking { at_ms: before });
            }
            (Some(_), Some((n, from, until, read))) => {
                *until = self.at_ms;
                if self.at_ms.saturating_sub(*read) >= PARTIAL_MS {
                    *read = self.at_ms;
                    tell(socket, &heard(*n, *from, self.at_ms, false));
                }
            }
            (None, Some((n, from, until, _))) => {
                if self.at_ms.saturating_sub(*until) >= QUIET_MS {
                    let (n, from, until) = (*n, *from, *until);
                    self.said = None;
                    tell(socket, &ToApp::Quiet { at_ms: until });
                    tell(socket, &heard(n, from, until, true));
                }
            }
            (None, None) => {}
        }
    }
}

fn speak(socket: &mut UnixStream, sentence: u64, text: &str) {
    let words: Vec<Word> = text
        .split_whitespace()
        .zip(0_u64..)
        .map(|(word, i)| Word {
            text: word.to_owned(),
            start_ms: i.saturating_mul(WORD_MS),
            end_ms: i.saturating_add(1).saturating_mul(WORD_MS),
        })
        .collect();
    let length_ms = words.last().map_or(0, |word| word.end_ms);
    let count = words.len();
    tell(
        socket,
        &ToApp::Voice {
            sentence,
            rate: 16_000,
            words,
            length_ms,
        },
    );
    for _ in 0..count {
        send(
            socket,
            &Frame::Voice {
                sentence,
                samples: vec![0; 1_600],
            },
        );
    }
    tell(socket, &ToApp::VoiceDone { sentence });
}

/// Serves the app until it goes away.
pub(crate) fn run(path: &str) {
    let Ok(mut socket) = UnixStream::connect(path) else {
        return;
    };
    let Ok(mut reader) = socket.try_clone() else {
        return;
    };
    tell(
        &mut socket,
        &ToApp::Ready {
            ears: "fake".to_owned(),
            words: "fake".to_owned(),
            voice: "fake".to_owned(),
        },
    );
    let mut hearing = Hearing::default();
    while let Ok(Some(frame)) = read_frame(&mut reader) {
        match frame {
            Frame::Microphone(samples) => hearing.take(&mut socket, &samples),
            Frame::Message(json) => match ToSpeech::parse(&json) {
                Ok(ToSpeech::Speak { sentence, text }) => speak(&mut socket, sentence, &text),
                Ok(ToSpeech::Cancel { sentence }) => {
                    tell(&mut socket, &ToApp::Cancelled { sentence });
                }
                Ok(ToSpeech::Taken { .. }) | Err(_) => {}
            },
            Frame::Voice { .. } => return,
        }
    }
}
