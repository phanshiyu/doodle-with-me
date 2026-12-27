//! What the app and the speech process say to each other over their socket.
//!
//! Each frame is a kind byte, a little-endian `u32` length, then the payload.

mod frame;
mod message;

pub use frame::{Frame, FrameError, MAX_PAYLOAD, read_frame};
pub use message::{MessageError, ToApp, ToSpeech, Word};
