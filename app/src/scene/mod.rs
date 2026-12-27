//! What is on the board and who drew it.

use std::collections::BTreeMap;

use crate::domain::page::{Boxed, Element, Json, Shape};

/// The most shapes of the person's that are kept.
const MOST_ELEMENTS: usize = 5_000;
/// The most room they may take: a board of long freehand lines fits many times over.
const MOST_WEIGHT: usize = 64 << 20;
/// The most boxes of the agent's that are kept.
const MOST_BOXES: usize = 500;

/// A rectangle on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
}

impl Rect {
    pub(crate) const fn right(self) -> i64 {
        self.x.saturating_add(self.width)
    }

    /// Whether the two come closer than `margin`.
    pub(crate) const fn touches(self, other: Self, margin: i64) -> bool {
        self.x < other.right().saturating_add(margin)
            && other.x < self.right().saturating_add(margin)
            && self.y < other.y.saturating_add(other.height).saturating_add(margin)
            && other.y < self.y.saturating_add(self.height).saturating_add(margin)
    }
}

/// A box of the agent's and the sentence that draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) boxed: Boxed,
    pub(crate) sentence: u64,
    /// The pen has finished it, so a later stop leaves it.
    pub(crate) done: bool,
}

impl Drawn {
    pub(crate) const fn rect(&self) -> Rect {
        Rect {
            x: self.boxed.x,
            y: self.boxed.y,
            width: self.boxed.width,
            height: self.boxed.height,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Scene {
    /// In the order the agent made them.
    boxes: Vec<Drawn>,
    /// The person's shapes, and the agent's that the person has changed.
    elements: BTreeMap<String, Element>,
    /// The room `elements` take.
    weight: usize,
}

impl Scene {
    pub(crate) fn add(&mut self, drawn: Drawn) {
        if self.boxes.len() >= MOST_BOXES {
            self.boxes.remove(0);
        }
        self.boxes.push(drawn);
    }

    /// Everything on the board, as the page is told it.
    pub(crate) fn shapes(&self) -> Vec<Shape> {
        let boxes = self
            .boxes
            .iter()
            .map(|drawn| Shape::Box(drawn.boxed.clone()));
        let elements = self.elements.values().cloned().map(Shape::Element);
        boxes.chain(elements).collect()
    }

    /// Where something already is.
    pub(crate) fn taken(&self) -> Vec<Rect> {
        let boxes = self.boxes.iter().map(Drawn::rect);
        boxes
            .chain(self.elements.values().filter_map(bounds))
            .collect()
    }

    /// The box the agent made last.
    pub(crate) fn last(&self) -> Option<Rect> {
        self.boxes.last().map(Drawn::rect)
    }

    /// The newest thing on the board that reads `label`.
    pub(crate) fn labelled(&self, label: &str) -> Option<Rect> {
        let wanted = label.trim().to_lowercase();
        let same = |text: &str| text.trim().to_lowercase() == wanted;
        let drawn = self
            .boxes
            .iter()
            .rev()
            .find(|drawn| same(&drawn.boxed.label));
        if let Some(drawn) = drawn {
            return Some(drawn.rect());
        }
        let text = self.elements.values().find(
            |element| matches!(element.rest.get("text"), Some(Json::Text(text)) if same(text)),
        )?;
        // A label inside a shape stands for the shape.
        if let Some(Json::Text(container)) = text.rest.get("containerId") {
            if let Some(drawn) = self
                .boxes
                .iter()
                .find(|drawn| drawn.boxed.shape == *container)
            {
                return Some(drawn.rect());
            }
            if let Some(rect) = self.elements.get(container).and_then(bounds) {
                return Some(rect);
            }
        }
        bounds(text)
    }

    /// What the person changed. A box of the agent's becomes the person's.
    pub(crate) fn person(&mut self, changed: Vec<Element>, removed: &[String]) {
        for element in changed {
            self.boxes.retain(|drawn| drawn.boxed.shape != element.id);
            self.keep(element);
        }
        for id in removed {
            self.boxes.retain(|drawn| drawn.boxed.shape != *id);
            self.forget(id);
        }
    }

    fn forget(&mut self, id: &str) {
        if let Some(old) = self.elements.remove(id) {
            self.weight = self.weight.saturating_sub(old.weight());
        }
    }

    /// Keeps the person's shape, unless the board is already as large as it may be.
    fn keep(&mut self, element: Element) {
        let new = !self.elements.contains_key(&element.id);
        self.forget(&element.id);
        let weight = self.weight.saturating_add(element.weight());
        if weight > MOST_WEIGHT || (new && self.elements.len() >= MOST_ELEMENTS) {
            return;
        }
        self.weight = weight;
        self.elements.insert(element.id.clone(), element);
    }

    /// The pen finished these.
    pub(crate) fn finish(&mut self, shapes: &[String]) -> bool {
        let mut changed = false;
        for drawn in &mut self.boxes {
            if !drawn.done && shapes.contains(&drawn.boxed.shape) {
                drawn.done = true;
                changed = true;
            }
        }
        changed
    }

    /// The pen finishes whatever these sentences draw.
    pub(crate) fn finish_sentences(&mut self, which: impl Fn(u64) -> bool) {
        for drawn in &mut self.boxes {
            if which(drawn.sentence) {
                drawn.done = true;
            }
        }
    }

    /// Takes away the half-drawn boxes of these sentences. Says whether there were any.
    pub(crate) fn drop_unfinished(&mut self, which: impl Fn(u64) -> bool) -> bool {
        let before = self.boxes.len();
        self.boxes
            .retain(|drawn| drawn.done || !which(drawn.sentence));
        before != self.boxes.len()
    }
}

/// A number from the page as whole pixels, held to a board anybody could use.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is first held to a range that fits"
)]
fn pixels(value: &Json) -> Option<i64> {
    const FAR: i64 = 1_000_000;
    match value {
        Json::Int(n) => Some((*n).clamp(-FAR, FAR)),
        Json::Float(n) if n.is_finite() => Some(n.clamp(-1e6, 1e6).round() as i64),
        _ => None,
    }
}

/// The space an element takes. A line or arrow may run left or up from where it starts.
fn bounds(element: &Element) -> Option<Rect> {
    if element.rest.get("isDeleted") == Some(&Json::Bool(true)) {
        return None;
    }
    let field = |name: &str| element.rest.get(name).and_then(pixels);
    let (x, y) = (field("x")?, field("y")?);
    let (mut left, mut top) = (x, y);
    let mut right = x.saturating_add(field("width").unwrap_or(0).max(0));
    let mut bottom = y.saturating_add(field("height").unwrap_or(0).max(0));
    if let Some(Json::List(points)) = element.rest.get("points") {
        for point in points {
            let Json::List(pair) = point else { continue };
            let mut pair = pair.iter().filter_map(pixels);
            let (Some(dx), Some(dy)) = (pair.next(), pair.next()) else {
                continue;
            };
            left = left.min(x.saturating_add(dx));
            right = right.max(x.saturating_add(dx));
            top = top.min(y.saturating_add(dy));
            bottom = bottom.max(y.saturating_add(dy));
        }
    }
    Some(Rect {
        x: left,
        y: top,
        width: right.saturating_sub(left),
        height: bottom.saturating_sub(top),
    })
}

#[cfg(test)]
mod tests;
