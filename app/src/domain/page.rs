//! What the app and the board page say to each other, as `docs/slice-1.md` and `docs/slice-2.md` fix it. Written by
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
    Circle,
    Diamond,
    Text,
    Arrow,
    Line,
    Ring,
    /// A freehand line through points of the agent's choosing, drawn smooth.
    Path,
}

impl Kind {
    /// An arrow or a line: it joins two things instead of taking a place of its own.
    pub(crate) const fn joins(self) -> bool {
        matches!(self, Self::Arrow | Self::Line)
    }
}

/// A shape the page builds out of several plain ones, which move as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Form {
    Database,
    Queue,
    Cache,
    Storage,
    Cloud,
    Person,
    Phone,
    Browser,
    /// Fully rounded ends, for a start or an end said in words.
    Pill,
    /// The dot a state diagram starts at, and the ringed one it ends at.
    Start,
    End,
    /// Sharp corners, for cells and frames.
    Cell,
}

/// What an end of an arrow looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Head {
    None,
    Arrow,
    Dot,
    Bar,
    /// Exactly one, one or more, and any number, in a table's connections.
    One,
    OneOrMany,
    Many,
}

/// Something of the agent's on the board, without its times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Mark {
    pub(crate) shape: String,
    pub(crate) kind: Kind,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    /// The words in a shape or on an arrow, or the text itself. May be empty.
    pub(crate) label: String,
    pub(crate) colour: Colour,
    /// The label sits at the top, because other things are inside.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) titled: bool,
    /// The way an arrow, line or path goes, from its `x` and `y`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) points: Vec<[i32; 2]>,
    /// What an arrow or line is tied to at each end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) form: Option<Form>,
    /// Lines under the title, as a table's columns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) rows: Vec<String>,
    /// A broken line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) dashed: bool,
    /// The end an arrow starts with and the one it ends with, when not the usual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tail: Option<Head>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) head: Option<Head>,
    /// The size its words are written at, when not the usual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) font: Option<u16>,
    /// How many of it there are, when it stands for several: a number or `N`. It is drawn as a
    /// stack with the count on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) count: Option<String>,
    /// Marks that are drawn with it and move with it. Each is named `shape~number`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) with: Vec<Self>,
    /// The person put it where it is. Its place is theirs, so the page keeps it there and goes
    /// on drawing what is written on it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) placed: bool,
}

impl Mark {
    /// A plain mark with no name yet.
    pub(crate) const fn new(kind: Kind, colour: Colour) -> Self {
        Self {
            shape: String::new(),
            kind,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            label: String::new(),
            colour,
            titled: false,
            points: Vec::new(),
            from: None,
            to: None,
            form: None,
            rows: Vec::new(),
            dashed: false,
            tail: None,
            head: None,
            font: None,
            count: None,
            with: Vec::new(),
            placed: false,
        }
    }

    /// The same, `dx` across and `dy` down, with what is drawn with it.
    pub(crate) fn shifted(&self, dx: i32, dy: i32) -> Self {
        let mut new = self.clone();
        new.x = new.x.saturating_add(dx);
        new.y = new.y.saturating_add(dy);
        new.with = self.with.iter().map(|m| m.shifted(dx, dy)).collect();
        new
    }

    /// Calls it `shape`, and what is drawn with it after it.
    pub(crate) fn name(&mut self, shape: &str) {
        shape.clone_into(&mut self.shape);
        for (n, mark) in (1_u32..).zip(&mut self.with) {
            mark.shape = format!("{shape}~{n}");
        }
    }
}

/// One thing the pen does, timed from the start of its sentence's sound. Its `shape` is what the
/// page reports as finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Stroke {
    /// Draws a new thing. The stroke's `shape` is the mark's.
    Draw {
        mark: Mark,
        start_ms: u64,
        end_ms: u64,
    },
    /// Moves a thing, or makes it bigger. `also` is what changes with it: what is inside, and the
    /// arrows and rings on it.
    Move {
        shape: String,
        mark: Mark,
        also: Vec<Mark>,
        start_ms: u64,
        end_ms: u64,
    },
    /// Changes things of the person's, which they asked for: one stroke for all that one sentence
    /// asks, so that it is one step to undo. `also` is what of the agent's changes with them.
    Adjust {
        shape: String,
        changes: Vec<Change>,
        also: Vec<Mark>,
        start_ms: u64,
        end_ms: u64,
    },
    /// Wipes things away.
    Erase {
        shape: String,
        targets: Vec<String>,
        start_ms: u64,
        end_ms: u64,
    },
}

/// What becomes of one of the person's shapes. What is left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    pub(crate) id: String,
    /// Its new `x` and `y`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) at: Option<[i32; 2]>,
    /// Its new width and height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) size: Option<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) colour: Option<Colour>,
    /// New words, on it or in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) text: Option<String>,
    /// The way an arrow goes now, from its new `x` and `y`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) points: Option<Vec<[i32; 2]>>,
    /// What an arrow that was loose is now tied to at its start and end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) ends: Option<[String; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) erase: bool,
}

/// An `adjust` stroke the person has undone (`back`) or done again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stepped {
    pub(crate) step: String,
    pub(crate) back: bool,
}

/// One thing on the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Shape {
    Mark(Mark),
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
/// The kind of thing the agent is doing. Only ever the kind: never a file name or a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Activity {
    Reading,
    Searching,
    Running,
    Thinking,
    /// A sentence with a drawing is on its way, or the pen is at it.
    Drawing,
}

/// What the call is still waiting for before it can listen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Need {
    Microphone,
    Speech,
    Agent,
}

/// Why the call can't hear the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Trouble {
    /// Speech died and is not coming back.
    SpeechGone,
    /// The microphone sends sound that is loud enough to be somebody talking, and speech hears no
    /// words in it.
    Silent,
}

/// The one thing the call bar says about whose turn it is. The app decides it; the page shows it.
/// What only the page knows (the line is lost, the call is over) the page says itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Status {
    /// From Join until the microphone runs, speech is loaded and the agent is there.
    GettingReady {
        waiting_for: Need,
    },
    /// The person's turn: the agent is listening and nothing is queued.
    GoAhead,
    /// Speech reports that somebody is talking.
    Hearing,
    /// The agent is at work, and it is not its voice.
    Working {
        what: Activity,
    },
    /// The agent's voice is playing.
    Talking,
    /// The person can't be heard.
    CantHear {
        why: Trouble,
    },
    Muted,
}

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
        /// What is said, shown while it plays. Empty when only the pen moves.
        text: String,
        rate: u32,
        words: Vec<Word>,
        length_ms: u64,
        strokes: Vec<Stroke>,
        /// A drawing finished without a word that talking doesn't pause or stop: only a `stop`
        /// with `kept` does.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        kept: bool,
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
        /// Stops the kept drawings up to `sentence` instead of the others.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        kept: bool,
    },
    Caption {
        who: Who,
        text: String,
    },
    /// Whose turn it is. `times` counts how often this state has been shown in this call, so that
    /// the page can make a sound the first time and a hint the first two.
    Status {
        status: Status,
        times: u32,
    },
    /// Asks for a picture of the board, answered with `picture` and the same number.
    Look {
        id: u64,
        /// One picture of each of these groups of shapes. None means one of the whole board.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        parts: Vec<Vec<String>>,
    },
    /// A pasted image's file, as a data URL. Sent before the `board` that shows it.
    Image {
        id: String,
        data: String,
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
    /// How much sound, in milliseconds, has gone out since the last of these that was louder than
    /// the page's own mark for talking. Numbers only; the page decides nothing by them.
    Loud {
        ms: u64,
    },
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
    /// What the person changed.
    Shapes {
        changed: Vec<Element>,
        removed: Vec<String>,
    },
    /// What the page itself put or changed on the board on the agent's word, as it really is.
    Drawn {
        changed: Vec<Element>,
        removed: Vec<String>,
        /// Shapes of the person's that a change left alone, because they had hold of them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        left: Vec<String>,
        /// Changes the person has undone, or done again.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        stepped: Vec<Stepped>,
    },
    /// The part of the board the person can see, in board coordinates.
    View {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    /// The answer to `look`: a PNG in base64 for each part asked for. None when they could not
    /// be made.
    Picture {
        id: u64,
        pngs: Vec<String>,
    },
    /// The file of an image the person pasted, as a data URL.
    Image {
        id: String,
        data: String,
    },
    /// A pasted image too large to send, even made smaller. There is no file of it here.
    ImageLost {
        id: String,
    },
}

/// The most shapes one message may change or remove.
const MOST_CHANGED: usize = 5_000;
/// The longest id of a shape.
const MOST_ID: usize = 128;
/// The most shapes one sentence can have finished.
const MOST_FINISHED: usize = 256;
/// The most one message from the page may hold. The other limits follow from it.
pub(crate) const MOST_MESSAGE: usize = 4 << 20;
/// The most the pictures of one answer may take together, in base64 characters.
pub(crate) const MOST_PICTURES: usize = MOST_MESSAGE / 2;
/// The most pictures one answer may carry.
const MOST_PARTS: usize = 3;
/// The most sound one `loud` report may say it has sent.
const MOST_LOUD_MS: u64 = 60_000;
/// The longest pasted image, as a data URL.
pub(crate) const MOST_IMAGE: usize = MOST_MESSAGE / 4 * 3;

impl FromPage {
    /// Whether the sizes are ones a real page would send.
    pub(crate) fn is_sane(&self) -> bool {
        let id = |id: &String| !id.is_empty() && id.len() <= MOST_ID;
        match self {
            Self::Progress { finished, .. } | Self::Stopped { finished, .. } => {
                finished.len() <= MOST_FINISHED && finished.iter().all(id)
            }
            Self::Drawn { left, stepped, .. }
                if left.len() > MOST_CHANGED
                    || !left.iter().all(id)
                    || stepped.len() > MOST_FINISHED
                    || !stepped.iter().all(|one| id(&one.step)) =>
            {
                false
            }
            Self::Shapes { changed, removed }
            | Self::Drawn {
                changed, removed, ..
            } => {
                changed.len() <= MOST_CHANGED
                    && removed.len() <= MOST_CHANGED
                    && changed.iter().all(|element| id(&element.id))
                    && removed.iter().all(id)
            }
            Self::Picture { pngs, .. } => {
                let together: usize = pngs.iter().map(String::len).sum();
                pngs.len() <= MOST_PARTS && together <= MOST_PICTURES
            }
            // A page reports every half second or so; a minute is more than any real report.
            Self::Loud { ms } => *ms <= MOST_LOUD_MS,
            Self::ImageLost { id: file } => id(file),
            Self::Image { id: file, data } => {
                id(file) && data.len() <= MOST_IMAGE && data.starts_with("data:image/")
            }
            Self::Join {}
            | Self::Mute { .. }
            | Self::HangUp {}
            | Self::Played { .. }
            | Self::View { .. } => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever passes has to fit in one message, or the socket is closed on the page.
    #[test]
    fn the_largest_answers_fit_in_one_message() {
        let answer = |each: usize| FromPage::Picture {
            id: 1,
            pngs: vec!["x".repeat(each); 3],
        };
        assert!(answer(MOST_PICTURES / 3).is_sane());
        assert!(!answer(MOST_PICTURES / 3 + 100).is_sane());
        assert!(MOST_PICTURES.saturating_add(1_024) < MOST_MESSAGE);
        assert!(MOST_IMAGE.saturating_add(1_024) < MOST_MESSAGE);
    }
}
