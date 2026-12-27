//! Frames: how the bytes on the socket are cut up.

use std::io::{self, Read, Write};

/// The largest payload. A longer one ends the connection.
pub const MAX_PAYLOAD: usize = 1 << 20;

const KIND_MESSAGE: u8 = 0;
const KIND_MICROPHONE: u8 = 1;
const KIND_VOICE: u8 = 2;
/// The bytes of the sentence number in front of voice sound.
const SENTENCE_LEN: usize = 8;

/// One frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// One JSON message.
    Message(Vec<u8>),
    /// Microphone sound: 16 kHz mono.
    Microphone(Vec<i16>),
    /// The sound of a sentence, mono, at the rate its `voice` message gave.
    Voice { sentence: u64, samples: Vec<i16> },
}

/// Why a frame could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("unknown frame kind {0}")]
    UnknownKind(u8),
    #[error("a payload of {0} bytes is over the limit")]
    TooLong(usize),
    #[error("a payload of {length} bytes is the wrong size for frame kind {kind}")]
    BadLength { kind: u8, length: usize },
    #[error("the connection ended inside a frame")]
    Truncated,
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl Frame {
    /// Writes the whole frame in one call.
    ///
    /// # Errors
    ///
    /// When the payload is over the limit or the writer fails.
    pub fn write(&self, out: &mut impl Write) -> Result<(), FrameError> {
        out.write_all(&self.encode()?)?;
        out.flush()?;
        Ok(())
    }

    /// The bytes of the frame, header and payload.
    ///
    /// # Errors
    ///
    /// When the payload is over [`MAX_PAYLOAD`].
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let (kind, length) = match self {
            Self::Message(json) => (KIND_MESSAGE, json.len()),
            Self::Microphone(samples) => (KIND_MICROPHONE, samples.len().saturating_mul(2)),
            Self::Voice { samples, .. } => (
                KIND_VOICE,
                samples.len().saturating_mul(2).saturating_add(SENTENCE_LEN),
            ),
        };
        if length > MAX_PAYLOAD {
            return Err(FrameError::TooLong(length));
        }
        let announced = u32::try_from(length).map_err(|_| FrameError::TooLong(length))?;
        let mut bytes = Vec::with_capacity(length.saturating_add(5));
        bytes.push(kind);
        bytes.extend_from_slice(&announced.to_le_bytes());
        match self {
            Self::Message(json) => bytes.extend_from_slice(json),
            Self::Microphone(samples) => put_samples(&mut bytes, samples),
            Self::Voice { sentence, samples } => {
                bytes.extend_from_slice(&sentence.to_le_bytes());
                put_samples(&mut bytes, samples);
            }
        }
        Ok(bytes)
    }
}

/// Reads the next frame. `None` when the connection closed between two frames.
///
/// # Errors
///
/// When the frame is cut short, too long, of an unknown kind or of an impossible length.
pub fn read_frame(input: &mut impl Read) -> Result<Option<Frame>, FrameError> {
    let mut kind = [0_u8; 1];
    loop {
        match input.read(&mut kind) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    let [kind] = kind;
    if kind > KIND_VOICE {
        return Err(FrameError::UnknownKind(kind));
    }
    let mut length = [0_u8; 4];
    fill(input, &mut length)?;
    let length = usize::try_from(u32::from_le_bytes(length)).unwrap_or(usize::MAX);
    // Checked before anything is allocated.
    if length > MAX_PAYLOAD {
        return Err(FrameError::TooLong(length));
    }
    let mut payload = vec![0_u8; length];
    fill(input, &mut payload)?;
    let bad = FrameError::BadLength { kind, length };
    match kind {
        KIND_MESSAGE => Ok(Some(Frame::Message(payload))),
        KIND_MICROPHONE => samples(&payload)
            .map(|samples| Some(Frame::Microphone(samples)))
            .ok_or(bad),
        _ => {
            let Some((sentence, sound)) = payload.split_first_chunk::<SENTENCE_LEN>() else {
                return Err(bad);
            };
            let sentence = u64::from_le_bytes(*sentence);
            samples(sound)
                .map(|samples| Some(Frame::Voice { sentence, samples }))
                .ok_or(bad)
        }
    }
}

fn fill(input: &mut impl Read, buffer: &mut [u8]) -> Result<(), FrameError> {
    input.read_exact(buffer).map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            FrameError::Truncated
        } else {
            error.into()
        }
    })
}

fn put_samples(bytes: &mut Vec<u8>, samples: &[i16]) {
    bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
}

/// `None` for an odd number of bytes.
fn samples(bytes: &[u8]) -> Option<Vec<i16>> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    rest.is_empty()
        .then(|| pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(mut bytes: &[u8]) -> Result<Option<Frame>, FrameError> {
        read_frame(&mut bytes)
    }

    fn header(kind: u8, length: u32) -> Vec<u8> {
        let mut bytes = vec![kind];
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes
    }

    #[test]
    fn every_kind_survives_a_round_trip() {
        let frames = [
            Frame::Message(b"{}".to_vec()),
            Frame::Microphone(vec![0, -1, i16::MAX, i16::MIN]),
            Frame::Voice {
                sentence: u64::MAX,
                samples: vec![7, -7],
            },
        ];
        let mut wire = Vec::new();
        for frame in &frames {
            assert!(frame.write(&mut wire).is_ok());
        }
        let mut input = wire.as_slice();
        for frame in &frames {
            assert!(matches!(read_frame(&mut input), Ok(Some(got)) if got == *frame));
        }
        assert!(matches!(read_frame(&mut input), Ok(None)));
    }

    #[test]
    fn the_layout_is_the_specified_one() {
        let voice = Frame::Voice {
            sentence: 1,
            samples: vec![258],
        };
        assert_eq!(
            voice.encode().ok(),
            Some(vec![2, 10, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 1])
        );
    }

    #[test]
    fn an_unknown_kind_is_refused() {
        assert!(matches!(
            read(&header(3, 0)),
            Err(FrameError::UnknownKind(3))
        ));
    }

    #[test]
    fn a_length_over_the_limit_is_refused_before_the_payload_arrives() {
        let over = u32::try_from(MAX_PAYLOAD).map_or(0, |limit| limit.saturating_add(1));
        assert!(matches!(
            read(&header(0, over)),
            Err(FrameError::TooLong(_))
        ));
        assert!(matches!(
            read(&header(0, u32::MAX)),
            Err(FrameError::TooLong(_))
        ));
        let long = Frame::Message(vec![0; MAX_PAYLOAD.saturating_add(1)]);
        assert!(matches!(long.encode(), Err(FrameError::TooLong(_))));
    }

    #[test]
    fn a_payload_of_exactly_the_limit_is_accepted() {
        let frame = Frame::Message(vec![b' '; MAX_PAYLOAD]);
        let wire = frame.encode().unwrap_or_default();
        assert!(matches!(read(&wire), Ok(Some(got)) if got == frame));
    }

    #[test]
    fn a_frame_cut_anywhere_is_truncated() {
        let wire = Frame::Microphone(vec![1, 2, 3])
            .encode()
            .unwrap_or_default();
        assert!(wire.len() > 1);
        for cut in 1..wire.len() {
            let part = wire.get(..cut).unwrap_or_default();
            assert!(
                matches!(read(part), Err(FrameError::Truncated)),
                "cut at {cut}"
            );
        }
    }

    #[test]
    fn impossible_lengths_are_refused() {
        for (kind, length) in [(1_u8, 3_u32), (2, 7), (2, 9)] {
            let mut wire = header(kind, length);
            wire.resize(wire.len().saturating_add(length as usize), 0);
            assert!(
                matches!(read(&wire), Err(FrameError::BadLength { .. })),
                "kind {kind}, {length} bytes"
            );
        }
    }
}
