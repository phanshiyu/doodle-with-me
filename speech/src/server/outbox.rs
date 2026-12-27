//! The one way out to the app. A cancelled sentence cannot get past it.
//!
//! An app that stops reading must not hold the lock for good, or `cancel` and `talking` would wait
//! behind it. A write that fails or times out may have left half a frame behind, so the
//! connection is closed; the reader then sees the end and the process stops.

use std::io::{self, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use doodle_speech_protocol::{Frame, FrameError, ToApp};

/// How long one write may wait for the app to read.
const WRITE_LIMIT: Duration = Duration::from_secs(2);

/// Writes a whole frame within the limit.
///
/// `write_all` will not do: a write that times out first hands back the part it did send, and
/// trying again would wait the whole limit once more.
fn send(socket: &mut UnixStream, frame: &Frame) -> Result<(), FrameError> {
    let bytes = frame.encode()?;
    let mut rest = bytes.as_slice();
    let started = Instant::now();
    while !rest.is_empty() {
        match socket.write(rest) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero).into()),
            Ok(sent) => rest = rest.get(sent..).unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
        if !rest.is_empty() && started.elapsed() >= WRITE_LIMIT {
            return Err(io::Error::from(io::ErrorKind::TimedOut).into());
        }
    }
    Ok(())
}

/// The writing half of the socket.
#[derive(Debug)]
pub(super) struct Outbox {
    out: Mutex<Out>,
}

#[derive(Debug)]
struct Out {
    socket: UnixStream,
    cancelled_through: Option<u64>,
    lost: bool,
}

impl Out {
    fn write(&mut self, frame: &Frame) {
        if self.lost {
            return;
        }
        if let Err(error) = send(&mut self.socket, frame) {
            self.lost = true;
            tracing::error!(%error, "the app is not taking frames; closing the connection");
            if self.socket.shutdown(Shutdown::Both).is_err() {
                tracing::debug!("the connection was already closed");
            }
        }
    }

    fn message(&mut self, message: &ToApp) {
        match message.frame() {
            Ok(frame) => self.write(&frame),
            Err(error) => tracing::error!(%error, "a message could not be encoded"),
        }
    }

    fn is_cancelled(&self, sentence: u64) -> bool {
        Some(sentence) <= self.cancelled_through
    }
}

impl Outbox {
    pub(super) fn new(socket: UnixStream) -> io::Result<Self> {
        socket.set_write_timeout(Some(WRITE_LIMIT))?;
        Ok(Self {
            out: Mutex::new(Out {
                socket,
                cancelled_through: None,
                lost: false,
            }),
        })
    }

    /// Whether a write failed and the connection was closed for it.
    pub(super) fn is_lost(&self) -> bool {
        self.out.lock().unwrap_or_else(PoisonError::into_inner).lost
    }

    fn with(&self, write: impl FnOnce(&mut Out)) {
        // A frame is written whole or the connection is lost, so a poisoned lock changes nothing.
        write(&mut self.out.lock().unwrap_or_else(PoisonError::into_inner));
    }

    pub(super) fn send(&self, message: &ToApp) {
        self.with(|out| out.message(message));
    }

    /// Sends a message about a sentence, unless it is cancelled.
    pub(super) fn send_about(&self, sentence: u64, message: &ToApp) {
        self.with(|out| {
            if !out.is_cancelled(sentence) {
                out.message(message);
            }
        });
    }

    /// Sends the sound of a sentence in frames of `most` samples, stopping if it is cancelled.
    /// Short frames keep a `cancelled` from waiting behind much sound.
    pub(super) fn voice(&self, sentence: u64, samples: &[i16], most: usize) {
        for piece in samples.chunks(most.max(1)) {
            let frame = Frame::Voice {
                sentence,
                samples: piece.to_vec(),
            };
            self.with(|out| {
                if !out.is_cancelled(sentence) {
                    out.write(&frame);
                }
            });
        }
    }

    /// Says `cancelled`, after which nothing for these sentences goes out.
    pub(super) fn cancel(&self, sentence: u64) {
        self.with(|out| {
            out.cancelled_through = out.cancelled_through.max(Some(sentence));
            out.message(&ToApp::Cancelled { sentence });
        });
    }
}

#[cfg(test)]
mod tests {
    use doodle_speech_protocol::read_frame;

    use super::*;

    #[test]
    fn nothing_of_a_cancelled_sentence_follows_cancelled() {
        let pair = UnixStream::pair();
        assert!(pair.is_ok());
        let Ok((ours, mut theirs)) = pair else { return };
        // Read as it is written: the socket holds only a few kilobytes.
        let reader = std::thread::spawn(move || {
            std::iter::from_fn(|| read_frame(&mut theirs).ok().flatten()).collect::<Vec<_>>()
        });
        let Ok(outbox) = Outbox::new(ours) else {
            return;
        };
        outbox.voice(1, &[1; 10], 2_400);
        outbox.cancel(2);
        outbox.voice(1, &[1; 10], 2_400);
        outbox.voice(2, &[1; 10], 2_400);
        outbox.send_about(2, &ToApp::VoiceDone { sentence: 2 });
        outbox.voice(3, &[1; 5_000], 2_400);
        drop(outbox);
        let frames = reader.join().unwrap_or_default();
        let voices: Vec<(u64, usize)> = frames
            .iter()
            .filter_map(|frame| match frame {
                Frame::Voice { sentence, samples } => Some((*sentence, samples.len())),
                _ => None,
            })
            .collect();
        assert_eq!(voices, [(1, 10), (3, 2_400), (3, 2_400), (3, 200)]);
        assert_eq!(frames.len(), 5);
    }

    #[test]
    fn an_app_that_never_reads_loses_the_connection_instead_of_blocking() {
        let pair = UnixStream::pair();
        assert!(pair.is_ok());
        let Ok((ours, never_read)) = pair else { return };
        let Ok(outbox) = Outbox::new(ours) else {
            return;
        };
        let started = Instant::now();
        outbox.voice(1, &vec![0; 100_000], 2_400);
        assert!(outbox.is_lost());
        outbox.cancel(1);
        // One wait of the limit, and nothing after it waits.
        assert!(started.elapsed() < Duration::from_secs(4));
        drop(never_read);
    }
}
