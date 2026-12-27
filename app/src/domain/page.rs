//! What the app and the board page say to each other, as `docs/slice-1.md` fixes it. Written by
//! hand and held to `board/src/protocol/examples.json`, like the page's own types.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Any JSON value. The person's shapes carry fields the app has no use for and hands back as they
/// came.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<Self>),
    Map(BTreeMap<String, Self>),
}

/// An Excalidraw element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Element {
    pub(crate) id: String,
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) version: u64,
    #[serde(flatten)]
    pub(crate) rest: BTreeMap<String, Json>,
}

impl Json {
    /// About how many bytes it takes to keep.
    fn weight(&self) -> usize {
        let held = match self {
            Self::Null | Self::Bool(_) | Self::Int(_) | Self::Float(_) => 0,
            Self::Text(text) => text.len(),
            Self::List(list) => list.iter().map(Self::weight).fold(0, usize::saturating_add),
            Self::Map(map) => weight_of(map),
        };
        held.saturating_add(size_of::<Self>())
    }
}

fn weight_of(map: &BTreeMap<String, Json>) -> usize {
    map.iter()
        .map(|(key, value)| key.len().saturating_add(value.weight()))
        .fold(0, usize::saturating_add)
}

impl Element {
    /// About how many bytes it takes to keep.
    pub(crate) fn weight(&self) -> usize {
        self.id
            .len()
            .saturating_add(self.kind.len())
            .saturating_add(weight_of(&self.rest))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Colour {
    Blue,
    Green,
    Yellow,
    Red,
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Box,
}

/// A box of the agent's, without its times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Boxed {
    pub(crate) shape: String,
    pub(crate) kind: Kind,
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
    pub(crate) label: String,
    pub(crate) colour: Colour,
}

/// A box to be drawn, timed from the start of its sentence's sound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stroke {
    pub(crate) shape: String,
    pub(crate) kind: Kind,
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
    pub(crate) label: String,
    pub(crate) colour: Colour,
    pub(crate) start_ms: u64,
    pub(crate) end_ms: u64,
}

/// One thing on the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Shape {
    Box(Boxed),
    Element(Element),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Word {
    pub(crate) text: String,
    pub(crate) start_ms: u64,
    pub(crate) end_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CallState {
    Waiting,
    Open,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Who {
    You,
    Agent,
}

/// App to page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ToPage {
    Board {
        shapes: Vec<Shape>,
    },
    Call {
        state: CallState,
    },
    Say {
        sentence: u64,
        rate: u32,
        words: Vec<Word>,
        length_ms: u64,
        strokes: Vec<Stroke>,
    },
    SayDone {
        sentence: u64,
    },
    Duck {
        sentence: u64,
    },
    Resume {
        sentence: u64,
    },
    Stop {
        sentence: u64,
    },
    Caption {
        who: Who,
        text: String,
    },
}

/// Page to app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum FromPage {
    Join {},
    Mute {
        on: bool,
    },
    HangUp {},
    Progress {
        sentence: u64,
        played_ms: u64,
        finished: Vec<String>,
    },
    Played {
        sentence: u64,
    },
    Stopped {
        sentence: u64,
        played_ms: u64,
        finished: Vec<String>,
    },
    Shapes {
        changed: Vec<Element>,
        removed: Vec<String>,
    },
}

/// The most shapes one message may change or remove.
const MOST_CHANGED: usize = 5_000;
/// The longest id of a shape.
const MOST_ID: usize = 128;
/// The most shapes one sentence can have finished.
const MOST_FINISHED: usize = 64;

impl FromPage {
    /// Whether the sizes are ones a real page would send.
    pub(crate) fn is_sane(&self) -> bool {
        let id = |id: &String| !id.is_empty() && id.len() <= MOST_ID;
        match self {
            Self::Progress { finished, .. } | Self::Stopped { finished, .. } => {
                finished.len() <= MOST_FINISHED && finished.iter().all(id)
            }
            Self::Shapes { changed, removed } => {
                changed.len() <= MOST_CHANGED
                    && removed.len() <= MOST_CHANGED
                    && changed.iter().all(|element| id(&element.id))
                    && removed.iter().all(id)
            }
            Self::Join {} | Self::Mute { .. } | Self::HangUp {} | Self::Played { .. } => true,
        }
    }
}
