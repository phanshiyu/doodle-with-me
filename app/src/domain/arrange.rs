//! The question of where the parts of a new diagram go and which way its arrows run, and the
//! answer. Sizes and places only, never a word of the diagram.

use serde::{Deserialize, Serialize};

use super::ports::Soon;

/// A part: `p` and its place in the list, or an area: `a` and its place.
pub(crate) type Name = String;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Part {
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// The area it is in.
    pub(crate) area: Option<usize>,
    /// It stays the size it is, however many arrows it has.
    pub(crate) still: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Area {
    pub(crate) parent: Option<usize>,
    /// The width of its title.
    pub(crate) title: f64,
    /// Its own direction, when it has one.
    pub(crate) across: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Link {
    pub(crate) from: Name,
    pub(crate) to: Name,
    /// The room its words take, or none.
    pub(crate) words: (f64, f64),
}

/// A diagram as sizes and links.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Question {
    /// Left to right, not top to bottom.
    pub(crate) across: bool,
    pub(crate) backwards: bool,
    /// The room an area keeps at its top, and on its other sides.
    pub(crate) heading: f64,
    pub(crate) padding: f64,
    /// The room an arrow keeps from a thing it doesn't join.
    pub(crate) clear: f64,
    pub(crate) parts: Vec<Part>,
    pub(crate) areas: Vec<Area>,
    pub(crate) links: Vec<Link>,
}

/// Where it all goes, each list in the order of the question.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Answer {
    /// Left, top, width and height.
    pub(crate) parts: Vec<[f64; 4]>,
    pub(crate) areas: Vec<[f64; 4]>,
    /// The points of each arrow, none for one from a thing to itself.
    pub(crate) ways: Vec<Vec<(f64, f64)>>,
    /// The middle of each arrow's words.
    pub(crate) words: Vec<Option<(f64, f64)>>,
}

/// Whoever sets out new diagrams. No answer means that we do it ourselves.
pub(crate) trait Arranger: Send + Sync + std::fmt::Debug {
    fn arrange(&self, question: Question) -> Soon<'_, Option<Answer>>;
}
