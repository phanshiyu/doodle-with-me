//! One call from hello to goodbye. It asks `turns` what to do and does it, keeping the voice, the
//! pen and the board in step.
//!
//! Everything arrives as a message on one queue and is dealt with one at a time, so nothing here
//! needs a lock. The outside world is reached through the ports in `domain`.

mod handle;
mod heap;
mod level;
mod live;
mod seeing;
mod status;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, oneshot};

use crate::app::layout::Book;
use crate::app::turns::{Clock, Turns};
use crate::domain::arrange::{Answer, Arranger};
use crate::domain::page::{Activity, FromPage, ToPage};
use crate::domain::ports::{Journal, Running, Speech, SpeechEvent};
use crate::domain::talk::{Look, Looking, News, Planning, Reason, Stock, Told, Want};
use crate::scene::Scene;

pub(crate) use handle::Handle;
use live::Live;

/// How often the clocks are looked at while a call is open.
const TICK: Duration = Duration::from_millis(20);
/// The most that can wait to be dealt with.
const MOST_WAITING: usize = 1_024;
/// Microphone samples per millisecond.
const PER_MS: u64 = 16;

/// What a call is made of, as `main` puts it together.
pub(crate) struct Call {
    pub(crate) speech: Box<dyn Speech>,
    pub(crate) journal: Box<dyn Journal>,
    pub(crate) page: Box<dyn Running>,
    pub(crate) hooks: Box<dyn Running>,
    /// The link that opens the board, once.
    pub(crate) link: String,
    /// A browser was opened on it. If not, the agent hands the link over.
    pub(crate) opened: bool,
}

/// Opens what a call needs.
pub(crate) trait Outside: Send + 'static {
    /// # Errors
    ///
    /// A sentence for the agent, when the call cannot be opened.
    fn open(&mut self, session: Handle) -> Result<Call, String>;

    /// Who sets out new diagrams. Without one we do it ourselves.
    fn arranger(&self) -> Option<Arc<dyn Arranger>> {
        None
    }
}

/// What goes to the page's socket.
#[derive(Debug, PartialEq)]
pub(crate) enum PageOut {
    Message(ToPage),
    Voice {
        sentence: u64,
        samples: Vec<i16>,
    },
    /// A newer tab has the call.
    Moved,
}

/// The answer to `start`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Started {
    Joined {
        note: Option<String>,
    },
    /// Nobody has joined yet.
    Waiting {
        link: String,
        note: Option<String>,
    },
    Failed(String),
}

/// What a hook is asking before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum About {
    /// Not a tool: nothing is about to run.
    Nothing,
    /// A tool is about to run, of this kind if it is one we have a word for.
    Tool(Option<Activity>),
}

/// Why a hook's tool call is held back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Held {
    /// The person said something.
    Words(Box<Told>, News),
    /// They are waiting in silence, and the agent should say something first.
    SayFirst,
}

/// The answer to `listen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Listened {
    /// Boxed because it is so much larger than the other answer.
    Said(Box<Told>, News),
    Ended,
}

/// The answer to `say`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sayed {
    /// The notes say how the drawing came out, and the news what the person did meanwhile.
    Queued {
        notes: Vec<String>,
        news: News,
    },
    CutIn(Told, News),
    /// Too many sentences wait, so this one was not queued.
    Full,
    Refused(String),
    Ended,
}

/// The answer to `look`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Looked {
    Saw(Look),
    /// The person cut in while the drawing was being waited for.
    CutIn(Told, News),
    Refused(String),
    Ended,
}

/// The answer to `plan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Took {
    Planned(Stock),
    Refused(String),
    Ended,
}

/// One thing for the session to deal with.
#[derive(Debug)]
pub(crate) enum Msg {
    Start {
        reply: oneshot::Sender<Started>,
    },
    Listen {
        call: u64,
        reply: oneshot::Sender<Listened>,
    },
    Say {
        call: u64,
        text: String,
        boxes: Vec<Want>,
        reasons: Vec<Reason>,
        reply: oneshot::Sender<Sayed>,
    },
    Plan {
        planning: Planning,
        set_out: Option<Answer>,
        reply: oneshot::Sender<Took>,
    },
    Look {
        call: u64,
        asked: Looking,
        reply: oneshot::Sender<Looked>,
    },
    End {
        done: oneshot::Sender<()>,
    },
    /// The agent gave up on a call.
    Cancel {
        call: u64,
    },
    PageConnected {
        page: u64,
        sender: mpsc::Sender<PageOut>,
    },
    PageGone {
        page: u64,
    },
    FromPage {
        page: u64,
        message: FromPage,
    },
    Microphone {
        page: u64,
        samples: Vec<i16>,
    },
    Speech(SpeechEvent),
    HookAsks {
        hook: u64,
        reply: oneshot::Sender<Option<Held>>,
        about: About,
    },
    HookAcks {
        hook: u64,
    },
    HookDies {
        hook: u64,
    },
    /// The agent's memory of the call was cut.
    Forgot,
}

/// The session's state between messages.
struct Session<O> {
    outside: O,
    handle: Handle,
    turns: Turns,
    scene: Scene,
    /// The diagrams planned in this call.
    book: Book,
    live: Option<Live>,
    /// Whether a call has been and gone.
    ended: bool,
    began: Instant,
    /// Shape ids are never reused.
    shapes: u64,
}

/// Starts a session. It ends, taking any call with it, when told to through the handle.
pub(crate) fn run<O: Outside>(outside: O) -> (Handle, tokio::task::JoinHandle<()>) {
    let (sender, mut inbox) = mpsc::channel(MOST_WAITING);
    let (stop, mut stopping) = mpsc::channel::<oneshot::Sender<()>>(1);
    let handle = Handle::new(sender, stop, outside.arranger());
    let mut session = Session {
        outside,
        handle: handle.clone(),
        turns: Turns::default(),
        scene: Scene::default(),
        book: Book::default(),
        live: None,
        ended: false,
        began: Instant::now(),
        shapes: 0,
    };
    let task = tokio::spawn(async move {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                done = stopping.recv() => {
                    session.end().await;
                    if let Some(done) = done {
                        done.send(()).ok();
                    }
                    break;
                }
                msg = inbox.recv() => match msg {
                    Some(msg) => session.take(msg).await,
                    None => break,
                },
                _ = tick.tick(), if session.live.is_some() => session.tick(),
            }
        }
    });
    (handle, task)
}

impl<O: Outside> Session<O> {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn clock(&self) -> Clock {
        Clock {
            mic_ms: self.live.as_ref().map_or(0, |live| live.samples / PER_MS),
            now_ms: self.now_ms(),
        }
    }
}
