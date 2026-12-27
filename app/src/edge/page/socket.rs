//! The page's socket: what it sends is checked here, and what it is sent is written here.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::extract::WebSocketUpgrade;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use axum::response::Response;
use tokio::sync::mpsc;

use crate::app::session::{Handle, PageOut};
use crate::domain::page::FromPage;

use super::Shared;

/// The most one message from the page may hold: a large board.
const MOST_MESSAGE: usize = 4 << 20;
/// The most microphone sound in one frame: two seconds.
const MOST_SOUND: usize = 64_000;
/// The most that can wait for the page. More, and it is not keeping up.
const MOST_QUEUED: usize = 1_024;
/// How long one write may wait.
const WRITE: Duration = Duration::from_secs(5);

/// The kind byte of binary frames.
const MICROPHONE: u8 = 1;
const VOICE: u8 = 2;

/// The close code that tells a tab a newer one has the call, so it stops dialling.
const MOVED: u16 = 4001;

pub(super) fn accept(shared: &Arc<Shared>, upgrade: WebSocketUpgrade) -> Response {
    let page = shared.pages.fetch_add(1, Ordering::Relaxed);
    let session = shared.session.clone();
    upgrade
        .max_message_size(MOST_MESSAGE)
        .max_frame_size(MOST_MESSAGE)
        .on_upgrade(move |socket| serve(socket, session, page))
}

async fn serve(mut socket: WebSocket, session: Handle, page: u64) {
    let (sender, mut queue) = mpsc::channel(MOST_QUEUED);
    session.page_connected(page, sender).await;
    loop {
        tokio::select! {
            out = queue.recv() => {
                let (message, last) = match out {
                    Some(PageOut::Message(message)) => {
                        let Ok(json) = serde_json::to_string(&message) else {
                            tracing::error!("a message could not be written");
                            continue;
                        };
                        (Message::text(json), false)
                    }
                    Some(PageOut::Voice { sentence, samples }) => (voice(sentence, &samples), false),
                    Some(PageOut::Moved) => (close(MOVED, "moved"), true),
                    None => (close(1000, "done"), true),
                };
                let sent = tokio::time::timeout(WRITE, socket.send(message)).await;
                if !matches!(sent, Ok(Ok(()))) || last {
                    break;
                }
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    if let Some(message) = message_from(text.as_str()) {
                        session.page_message(page, message).await;
                    } else {
                        // The content stays out of the log.
                        tracing::warn!(bytes = text.len(), "the page sent something odd");
                    }
                }
                Some(Ok(Message::Binary(bytes))) => {
                    if let Some(samples) = sound_from(&bytes) {
                        session.microphone(page, samples).await;
                    } else {
                        tracing::warn!(bytes = bytes.len(), "the page sent odd sound");
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
            }
        }
    }
    session.page_gone(page).await;
}

fn close(code: u16, reason: &'static str) -> Message {
    Message::Close(Some(CloseFrame {
        code,
        reason: reason.into(),
    }))
}

/// The page's message, if it is one.
pub(super) fn message_from(text: &str) -> Option<FromPage> {
    serde_json::from_str::<FromPage>(text)
        .ok()
        .filter(FromPage::is_sane)
}

/// Microphone sound: the kind byte, then 16-bit little endian mono at 16 kHz.
pub(super) fn sound_from(bytes: &[u8]) -> Option<Vec<i16>> {
    let (kind, sound) = bytes.split_first()?;
    let (pairs, rest) = sound.as_chunks::<2>();
    let right = *kind == MICROPHONE && rest.is_empty() && sound.len() <= MOST_SOUND;
    right.then(|| pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect())
}

fn voice(sentence: u64, samples: &[i16]) -> Message {
    let mut frame = vec![VOICE];
    frame.extend_from_slice(&sentence.to_le_bytes());
    frame.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    Message::binary(frame)
}
