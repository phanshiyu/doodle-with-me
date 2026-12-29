//! A diagram as the things it is shown in, each with its place and what has to be there first.

use std::collections::BTreeMap;

use crate::domain::page::{Colour, Kind, Mark};
use crate::scene::{Rect, pixel};

use super::geometry::{FONT, room};

/// One thing of a diagram: what the agent shows by one name.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    /// What it is, the same however the plan is changed.
    pub(crate) key: String,
    pub(crate) name: String,
    /// Other names it answers to.
    pub(crate) aliases: Vec<String>,
    /// Where it goes. Its `shape` is empty until it is shown.
    pub(crate) mark: Mark,
    /// The things that have to be shown before it, by key.
    pub(crate) needs: Vec<String>,
    /// What it is inside, by key.
    pub(crate) holder: Option<String>,
    /// What it joins, by key.
    pub(crate) ends: Option<[String; 2]>,
    /// Whether an arrow is tied to its ends, so that it follows them.
    pub(crate) tied: bool,
    /// Part of the frame of the diagram: it comes along without being asked for.
    pub(crate) framing: bool,
    /// The parts of the frame that come with it, by key, besides what holds it.
    pub(crate) brings: Vec<String>,
    /// The row it is in, in a graph folded into rows.
    pub(crate) row: Option<usize>,
}

impl Piece {
    pub(super) const fn new(key: String, name: String, mark: Mark) -> Self {
        Self {
            key,
            name,
            aliases: Vec::new(),
            mark,
            needs: Vec::new(),
            holder: None,
            ends: None,
            tied: false,
            framing: false,
            brings: Vec::new(),
            row: None,
        }
    }

    pub(crate) fn rect(&self) -> Rect {
        Rect::of(&self.mark)
    }

    /// The room it and what is drawn with it take.
    pub(crate) fn extent(&self) -> Rect {
        self.mark
            .with
            .iter()
            .map(Rect::of)
            .fold(self.rect(), Rect::union)
    }
}

/// A mark in a place.
pub(super) fn boxed(kind: Kind, at: Rect, label: &str, colour: Colour) -> Mark {
    let mut mark = Mark::new(kind, colour);
    mark.x = pixel(at.x);
    mark.y = pixel(at.y);
    mark.width = pixel(at.width);
    mark.height = pixel(at.height);
    label.clone_into(&mut mark.label);
    mark.font = Some(FONT);
    mark
}

/// Words on their own, their top left corner at `x`, `y`.
pub(super) fn words(x: f64, y: f64, text: &str, font: u16) -> Mark {
    let (width, height) = room(text, font);
    let mut mark = boxed(
        Kind::Text,
        Rect::new(x, y, width, height),
        text,
        Colour::Plain,
    );
    mark.font = Some(font);
    mark
}

/// A line or arrow through `path`.
pub(super) fn path(kind: Kind, path: &[(f64, f64)], colour: Colour) -> Mark {
    let mut mark = Mark::new(kind, colour);
    let Some(&(x, y)) = path.first() else {
        return mark;
    };
    let bounds = Rect::around(path).unwrap_or_default();
    mark.x = pixel(x);
    mark.y = pixel(y);
    mark.width = pixel(bounds.width);
    mark.height = pixel(bounds.height);
    mark.points = path
        .iter()
        .map(|(px, py)| [pixel(px - x), pixel(py - y)])
        .collect();
    mark.font = Some(FONT);
    mark
}

/// Gives each name that is used twice a number, in the order given.
#[derive(Debug, Default)]
pub(super) struct Names {
    used: BTreeMap<String, u32>,
}

impl Names {
    pub(super) fn take(&mut self, wanted: &str) -> String {
        let flat = wanted.split_whitespace().collect::<Vec<_>>().join(" ");
        let wanted = if flat.is_empty() {
            "thing".to_owned()
        } else {
            flat
        };
        let mut name = wanted.clone();
        loop {
            let count = self.used.entry(name.to_lowercase()).or_insert(0);
            *count = count.saturating_add(1);
            if *count == 1 {
                return name;
            }
            name = format!("{wanted} {count}");
        }
    }
}
