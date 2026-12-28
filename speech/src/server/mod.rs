//! Takes requests from the app, gives each engine a thread and drops what was cancelled.

pub(crate) mod listening;
mod outbox;
mod warm;

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use doodle_speech_protocol::{Frame, FrameError, ToApp, ToSpeech, read_frame};
use listening::{Job, Listening};
use outbox::Outbox;
use warm::{Openers, Warm};

use crate::ears::{Change, Ear};
use crate::voice::{Cancel, Speaker, Speech, VoiceError};
use crate::words::{self, Recogniser, WORTH_ANOTHER_MS};

/// The longest sentence accepted, in characters.
const MOST_CHARS: usize = 2_000;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ServerError {
    #[error("the socket could not be used: {0}")]
    Socket(#[from] std::io::Error),
    #[error("the app sent a bad frame: {0}")]
    Frame(#[from] FrameError),
    #[error("a worker stopped")]
    WorkerStopped,
    #[error("the app stopped reading")]
    Lost,
}

/// What the ears thread is told.
enum Microphone {
    Sound(Vec<i16>),
    Taken(u64),
}

/// What the words thread is told, in the order of the sound.
enum Heard {
    Sound(Vec<i16>),
    Change(Change),
    Taken(u64),
}

/// The speech to text models.
struct Words {
    first: Box<dyn Recogniser>,
    backup: Option<Box<dyn Recogniser>>,
}

struct Sentence {
    number: u64,
    text: String,
}

/// The loaded models and their names.
pub(crate) struct Engines {
    pub(crate) ear: Box<dyn Ear>,
    pub(crate) recogniser: Box<dyn Recogniser>,
    /// Asked when `recogniser` finds no words in real speech.
    pub(crate) backup: Option<Box<dyn Recogniser>>,
    pub(crate) speaker: Box<dyn Speaker>,
    pub(crate) ears_name: String,
    pub(crate) words_name: String,
    pub(crate) voice_name: String,
}

impl std::fmt::Debug for Engines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engines").finish_non_exhaustive()
    }
}

/// Tells the app that loading failed, with a fixed code.
pub(crate) fn report_failure(socket: UnixStream, what: &str) {
    match Outbox::new(socket) {
        Ok(outbox) => outbox.send(&ToApp::Failed {
            what: what.to_owned(),
            sentence: None,
        }),
        Err(error) => tracing::warn!(%error, "the app could not be told"),
    }
}

/// Serves the app until it goes away.
pub(crate) fn serve(socket: UnixStream, engines: Engines) -> Result<(), ServerError> {
    let mut reader = std::io::BufReader::new(socket.try_clone()?);
    let outbox = Arc::new(Outbox::new(socket)?);
    let cancel = Arc::new(Cancel::default());
    let (microphone, from_app) = channel();
    let (to_words, from_ears) = channel();
    let (to_voice, sentences) = channel();

    let out = Arc::clone(&outbox);
    let Engines {
        ear,
        recogniser,
        backup,
        speaker,
        ears_name,
        words_name,
        voice_name,
    } = engines;
    let warm = Arc::new(Warm::default());
    let heard_by = Arc::clone(&warm);
    spawn("ears", move || {
        listen(ear, &from_app, &to_words, &out, &heard_by);
    })?;
    let out = Arc::clone(&outbox);
    spawn("words", move || {
        let words = Words {
            first: recogniser,
            backup,
        };
        transcribe(words, &from_ears, &out);
    })?;
    let (out, stop) = (Arc::clone(&outbox), Arc::clone(&cancel));
    let warming = Arc::clone(&warm);
    spawn("voice", move || {
        speak(speaker, &sentences, &stop, &out, &warming);
    })?;

    outbox.send(&ToApp::Ready {
        ears: ears_name,
        words: words_name,
        voice: voice_name,
    });
    let result = read(&mut reader, &microphone, &to_voice, &cancel, &outbox, &warm);
    // Stop any synthesis; the threads go when the process does.
    cancel.through(u64::MAX);
    if outbox.is_lost() {
        return Err(ServerError::Lost);
    }
    result
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), ServerError> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)?;
    Ok(())
}

fn read(
    reader: &mut impl std::io::Read,
    microphone: &Sender<Microphone>,
    voice: &Sender<Sentence>,
    cancel: &Cancel,
    outbox: &Outbox,
    warm: &Warm,
) -> Result<(), ServerError> {
    let gone = |_| ServerError::WorkerStopped;
    while let Some(frame) = read_frame(reader)? {
        match frame {
            Frame::Microphone(samples) => microphone
                .send(Microphone::Sound(samples))
                .map_err(|_| ServerError::WorkerStopped)?,
            Frame::Message(json) => match ToSpeech::parse(&json) {
                Ok(ToSpeech::Speak { sentence, text }) if text.chars().count() <= MOST_CHARS => {
                    voice
                        .send(Sentence {
                            number: sentence,
                            text,
                        })
                        .map_err(|_| ServerError::WorkerStopped)?;
                    warm.give_way();
                }
                Ok(ToSpeech::Speak { sentence, .. }) => outbox.send(&ToApp::Failed {
                    what: "too_long".to_owned(),
                    sentence: Some(sentence),
                }),
                Ok(ToSpeech::Cancel { sentence }) => {
                    let started = Instant::now();
                    outbox.cancel(sentence);
                    cancel.through(sentence);
                    tracing::info!(us = started.elapsed().as_micros(), "cancelled");
                }
                Ok(ToSpeech::Taken { until_ms }) => {
                    microphone.send(Microphone::Taken(until_ms)).map_err(gone)?;
                }
                Err(error) => {
                    tracing::warn!(%error, bytes = json.len(), "a message was ignored");
                    outbox.send(&ToApp::Failed {
                        what: "bad_message".to_owned(),
                        sentence: None,
                    });
                }
            },
            // Voice only goes the other way.
            Frame::Voice { .. } => return Err(FrameError::UnknownKind(2).into()),
        }
    }
    Ok(())
}

/// The ears thread. It does nothing slow, so `talking` is never held up by a transcription.
fn listen(
    mut ear: Box<dyn Ear>,
    from_app: &Receiver<Microphone>,
    words: &Sender<Heard>,
    outbox: &Outbox,
    warm: &Warm,
) {
    for input in from_app {
        let sent = match input {
            Microphone::Taken(until_ms) => words.send(Heard::Taken(until_ms)),
            Microphone::Sound(samples) => {
                let changes = ear.hear(&samples);
                for change in &changes {
                    warm.talking(matches!(change, Change::Talking { .. }));
                    outbox.send(&match *change {
                        Change::Talking { at_ms } => ToApp::Talking { at_ms },
                        Change::Quiet { at_ms } => ToApp::Quiet { at_ms },
                    });
                }
                words.send(Heard::Sound(samples)).and_then(|()| {
                    changes
                        .into_iter()
                        .try_for_each(|change| words.send(Heard::Change(change)))
                })
            }
        };
        if sent.is_err() {
            return;
        }
    }
}

/// The words thread. It takes in everything waiting before it reads partial speech, so a slow
/// reading never builds a queue of them.
fn transcribe(mut words: Words, from_ears: &Receiver<Heard>, outbox: &Outbox) {
    let mut listening = Listening::default();
    while let Ok(first) = from_ears.recv() {
        let mut next = Some(first);
        while let Some(input) = next {
            match input {
                Heard::Sound(samples) => listening.audio(&samples),
                Heard::Change(Change::Talking { at_ms }) => listening.talking(at_ms),
                Heard::Change(Change::Quiet { at_ms }) => {
                    let job = listening.quiet(at_ms);
                    report(&mut words, &listening, &job, outbox);
                }
                Heard::Taken(until_ms) => {
                    if let Some(job) = listening.taken(until_ms) {
                        report(&mut words, &listening, &job, outbox);
                    }
                }
            }
            next = from_ears.try_recv().ok();
        }
        if let Some(job) = listening.partial() {
            report(&mut words, &listening, &job, outbox);
        }
    }
}

fn report(words: &mut Words, listening: &Listening, job: &Job, outbox: &Outbox) {
    let started = Instant::now();
    let samples = listening.samples(job);
    // Only a final reading is worth a second try; a partial one comes again anyway.
    let spoken_ms = if job.settled {
        job.until_ms.saturating_sub(job.from_ms)
    } else {
        0
    };
    let other = words.backup.as_deref_mut();
    let read = words::read(words.first.as_mut(), other, samples, spoken_ms);
    match read {
        Ok(heard) => {
            tracing::info!(
                samples = samples.len(),
                settled = job.settled,
                ms = started.elapsed().as_millis(),
                "transcribed"
            );
            let unclear = spoken_ms >= WORTH_ANOTHER_MS && heard.text.is_empty();
            outbox.send(&ToApp::Heard {
                from_ms: job.from_ms,
                until_ms: job.until_ms,
                text: heard.text,
                sure: heard.sure,
                settled: job.settled,
            });
            if unclear {
                outbox.send(&ToApp::Unclear {
                    until_ms: job.until_ms,
                });
            }
        }
        Err(error) => {
            tracing::error!(%error, "transcription failed");
            outbox.send(&ToApp::Failed {
                what: "recognition".to_owned(),
                sentence: None,
            });
        }
    }
}

/// The voice thread.
fn speak(
    mut voice: Box<dyn Speaker>,
    sentences: &Receiver<Sentence>,
    cancel: &Cancel,
    outbox: &Outbox,
    warm: &Warm,
) {
    let rate = voice.rate();
    // 100 ms of sound.
    let frame = usize::try_from(rate / 10).unwrap_or(1);
    let mut openers = Openers::of(voice.as_ref());
    loop {
        // Real sentences come first. With none waiting and nobody talking, an opening is made.
        let ahead = warm.number();
        let next = match sentences.try_recv() {
            Ok(sentence) => Ok(sentence),
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) if openers.left() && !warm.is_talking() => {
                openers.make(voice.as_mut(), ahead, warm);
                continue;
            }
            Err(TryRecvError::Empty) if openers.left() => {
                sentences.recv_timeout(Duration::from_millis(200))
            }
            Err(TryRecvError::Empty) => sentences.recv().map_err(RecvTimeoutError::from),
        };
        let Sentence { number, text } = match next {
            Ok(sentence) => sentence,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if cancel.is_cancelled(number) {
            continue;
        }
        let started = Instant::now();
        let made = voice.say(number, &text, cancel, &mut |speech| match speech {
            Speech::Timing { words, length_ms } => {
                tracing::info!(ms = started.elapsed().as_millis(), length_ms, "speaking");
                outbox.send_about(
                    number,
                    &ToApp::Voice {
                        sentence: number,
                        rate,
                        words,
                        length_ms,
                    },
                );
            }
            Speech::Sound(samples) => outbox.voice(number, &samples, frame),
            Speech::Retimed { words, length_ms } => outbox.send_about(
                number,
                &ToApp::Retimed {
                    sentence: number,
                    words,
                    length_ms,
                },
            ),
        });
        match made {
            Ok(()) => outbox.send_about(number, &ToApp::VoiceDone { sentence: number }),
            Err(error) => {
                tracing::error!(%error, "synthesis failed");
                let what = match error {
                    VoiceError::Phonemes => "phonemes",
                    VoiceError::TooLong => "too_long",
                    VoiceError::UnknownAdapter(_)
                    | VoiceError::Record(_)
                    | VoiceError::Missing(_)
                    | VoiceError::Load(_)
                    | VoiceError::Run => "synthesis",
                };
                outbox.send_about(
                    number,
                    &ToApp::Failed {
                        what: what.to_owned(),
                        sentence: Some(number),
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
