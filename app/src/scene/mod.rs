//! What is on the board, who drew it, and what the person has done to it.
//!
//! The agent's things are kept as marks, in the order they were made. A thing the person changes
//! leaves that list and is theirs from then on, as an Excalidraw element. What the page says it
//! really drew is kept beside the marks, and `look` reads that.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::page::{Element, Json, Mark, Shape};
use crate::domain::talk::Picture;

mod check;
#[cfg(test)]
pub(crate) mod fake_page;
mod geometry;
mod gesture;
mod look;
mod news;
mod parts;
mod things;

pub(crate) use check::check;
pub(crate) use geometry::{Point, Rect, cross, length, path_of, pixel};
pub(crate) use look::Snapshot;
pub(crate) use news::Changes;
pub(crate) use parts::Part;
pub(crate) use things::{Thing, ThingKind};

/// The most shapes of the person's that are kept.
const MOST_ELEMENTS: usize = 5_000;
/// The most room they may take: a board of long freehand lines fits many times over.
const MOST_WEIGHT: usize = 64 << 20;
/// The most things of the agent's that are kept.
const MOST_ITEMS: usize = 500;
/// The most room pasted images may take together.
const MOST_IMAGES: usize = 16 << 20;
/// The most requests that could not be drawn are remembered.
const MOST_MISSED: usize = 16;

/// Something of the agent's and the sentence that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) mark: Mark,
    /// What the agent calls it.
    pub(crate) name: String,
    pub(crate) sentence: u64,
    /// What a ring is around.
    pub(crate) around: Vec<String>,
}

/// What the pen has still to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Act {
    Draw(Mark),
    Move { mark: Mark, also: Vec<Mark> },
    Erase { targets: Vec<String> },
}

/// How to take an unfinished action back.
#[derive(Debug, Clone)]
enum Undo {
    Draw(String),
    Change(Vec<Item>),
    Erase(Vec<(usize, Item)>),
}

#[derive(Debug, Clone)]
struct Pending {
    /// The stroke's `shape`.
    id: String,
    sentence: u64,
    act: Act,
    undo: Undo,
}

#[derive(Debug, Default)]
pub(crate) struct Scene {
    /// In the order the agent made them.
    items: Vec<Item>,
    pending: Vec<Pending>,
    /// The person's shapes, and the agent's that the person has changed.
    elements: BTreeMap<String, Element>,
    /// The room `elements` take.
    weight: usize,
    /// The agent's shapes as the page says it drew them.
    seen: BTreeMap<String, Element>,
    /// What shapes without words are called.
    names: BTreeMap<String, String>,
    /// How many of each kind the person has made.
    counts: BTreeMap<&'static str, u32>,
    /// Pasted images, as data URLs by file id.
    images: BTreeMap<String, String>,
    /// The part of the board the person can see.
    view: Option<Rect>,
    /// What was asked for and isn't there: its name, and why.
    missed: Vec<(String, String)>,
    /// What the person changed since the agent was last told.
    news: Changes,
    /// The pictures of the person's change, while they still show the board: each with its line.
    pictures: Vec<Picture>,
    /// How each thing was at the agent's last look.
    looked: Option<Snapshot>,
}

fn text_of<'a>(element: &'a Element, field: &str) -> Option<&'a str> {
    match element.rest.get(field) {
        Some(Json::Text(text)) => Some(text),
        _ => None,
    }
}

fn number_of(element: &Element, field: &str) -> Option<f64> {
    match element.rest.get(field)? {
        Json::Int(n) => i32::try_from((*n).clamp(-1_000_000, 1_000_000))
            .ok()
            .map(f64::from),
        Json::Float(n) if n.is_finite() => Some(n.clamp(-1e6, 1e6)),
        _ => None,
    }
}

fn deleted(element: &Element) -> bool {
    element.rest.get("isDeleted") == Some(&Json::Bool(true))
}

/// The shape a label belongs to, or the element itself.
fn unit_of(element: &Element) -> &str {
    text_of(element, "containerId").unwrap_or(&element.id)
}

/// The corners of a line, arrow or freehand stroke, where they are on the board.
fn path(element: &Element) -> Vec<Point> {
    let (Some(x), Some(y)) = (number_of(element, "x"), number_of(element, "y")) else {
        return Vec::new();
    };
    let Some(Json::List(points)) = element.rest.get("points") else {
        return Vec::new();
    };
    points
        .iter()
        .filter_map(|point| {
            let Json::List(pair) = point else { return None };
            let mut pair = pair.iter().filter_map(|value| match value {
                Json::Int(n) => i32::try_from(*n).ok().map(f64::from),
                Json::Float(n) if n.is_finite() => Some(n.clamp(-1e6, 1e6)),
                _ => None,
            });
            Some((x + pair.next()?, y + pair.next()?))
        })
        .collect()
}

/// The space an element takes. A line or arrow may run left or up from where it starts.
fn bounds(element: &Element) -> Option<Rect> {
    if deleted(element) {
        return None;
    }
    let (x, y) = (number_of(element, "x")?, number_of(element, "y")?);
    Rect::around(&path(element)).or_else(|| {
        Some(Rect::new(
            x,
            y,
            number_of(element, "width").unwrap_or(0.0).max(0.0),
            number_of(element, "height").unwrap_or(0.0).max(0.0),
        ))
    })
}

impl Scene {
    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }

    pub(crate) fn item(&self, shape: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.mark.shape == shape)
    }

    /// Puts a new thing of the agent's on the board; the pen has yet to draw it.
    pub(crate) fn draw(&mut self, item: Item) {
        if self.items.len() >= MOST_ITEMS {
            let old = self.items.remove(0);
            self.seen.remove(&old.mark.shape);
        }
        // Drawing something of that name settles that it was missing.
        self.missed.retain(|(name, _)| *name != item.name);
        self.pending.push(Pending {
            id: item.mark.shape.clone(),
            sentence: item.sentence,
            act: Act::Draw(item.mark.clone()),
            undo: Undo::Draw(item.mark.shape.clone()),
        });
        self.items.push(item);
    }

    /// Changes things of the agent's: the first mark is the one that moves or grows.
    pub(crate) fn change(&mut self, id: String, sentence: u64, mark: Mark, also: Vec<Mark>) {
        let mut before = Vec::new();
        for new in std::iter::once(&mark).chain(&also) {
            if let Some(item) = self.items.iter_mut().find(|i| i.mark.shape == new.shape) {
                before.push(item.clone());
                item.mark = new.clone();
            }
        }
        self.pending.push(Pending {
            id,
            sentence,
            act: Act::Move { mark, also },
            undo: Undo::Change(before),
        });
    }

    pub(crate) fn erase(&mut self, id: String, sentence: u64, targets: Vec<String>) {
        let mut gone = Vec::new();
        for (at, item) in self.items.iter().enumerate() {
            if targets.contains(&item.mark.shape) {
                gone.push((at, item.clone()));
            }
        }
        self.items
            .retain(|item| !targets.contains(&item.mark.shape));
        self.pending.push(Pending {
            id,
            sentence,
            act: Act::Erase { targets },
            undo: Undo::Erase(gone),
        });
    }

    /// What the pen has to do for the stroke with this `shape`, if it is still to be done.
    pub(crate) fn act(&self, id: &str) -> Option<&Act> {
        self.pending
            .iter()
            .find(|pending| pending.id == id)
            .map(|pending| &pending.act)
    }

    /// Whether the pen still has work.
    pub(crate) const fn drawing(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Puts right a new thing the pen has not been told of yet.
    pub(crate) fn replan(&mut self, mark: Mark) {
        for pending in &mut self.pending {
            if pending.id == mark.shape && matches!(pending.act, Act::Draw(_)) {
                pending.act = Act::Draw(mark.clone());
            }
        }
        if let Some(item) = self.items.iter_mut().find(|i| i.mark.shape == mark.shape) {
            item.mark = mark;
        }
    }

    /// Notes something that was asked for and isn't drawn.
    pub(crate) fn miss(&mut self, name: &str, why: &str) {
        self.missed.retain(|(known, _)| known != name);
        if self.missed.len() >= MOST_MISSED {
            self.missed.remove(0);
        }
        self.missed.push((name.to_owned(), why.to_owned()));
    }

    /// Everything on the board, as the page is told it.
    pub(crate) fn shapes(&self) -> Vec<Shape> {
        let marks = self.items.iter().map(|item| Shape::Mark(item.mark.clone()));
        let elements = self.elements.values().cloned().map(Shape::Element);
        marks.chain(elements).collect()
    }

    pub(crate) fn images(&self) -> impl Iterator<Item = (&String, &String)> {
        self.images.iter()
    }

    /// Keeps a pasted image's file, unless the images already take as much room as they may.
    pub(crate) fn image(&mut self, id: String, data: String) -> bool {
        let held: usize = self.images.values().map(String::len).sum();
        if self.images.contains_key(&id) || held.saturating_add(data.len()) > MOST_IMAGES {
            return false;
        }
        self.images.insert(id, data);
        true
    }

    pub(crate) const fn set_view(&mut self, view: Rect) {
        self.view = Some(view);
    }

    pub(crate) fn set_pictures(&mut self, pictures: Vec<Picture>) {
        self.pictures = pictures;
    }

    pub(crate) fn pictures(&self) -> &[Picture] {
        &self.pictures
    }

    /// What the person changed. A thing of the agent's becomes the person's.
    pub(crate) fn person(&mut self, changed: Vec<Element>, removed: &[String]) {
        // The last pictures show the board before this.
        self.pictures.clear();
        for element in &changed {
            let unit = unit_of(element).to_owned();
            self.news_about(&unit);
        }
        for id in removed {
            let unit = self
                .elements
                .get(id)
                .or_else(|| self.seen.get(id))
                .map_or_else(|| id.clone(), |element| unit_of(element).to_owned());
            self.news_about(&unit);
        }
        for element in changed {
            let unit = unit_of(&element).to_owned();
            self.take_over(&unit);
            self.seen.remove(&element.id);
            self.keep(element);
        }
        for id in removed {
            if self.item(id).is_some() {
                self.take_over(id);
            }
            self.seen.remove(id);
            self.forget(id);
        }
    }

    /// What the page drew or moved on the agent's word, as it really is.
    pub(crate) fn drawn(&mut self, changed: Vec<Element>, removed: &[String]) {
        for element in changed {
            if self.elements.contains_key(&element.id) {
                // An arrow of the person's that followed a thing the agent moved.
                self.keep(element);
                continue;
            }
            let unit = unit_of(&element);
            let busy = |shape: &str| {
                self.pending.iter().any(|pending| match &pending.act {
                    Act::Draw(_) => false,
                    Act::Move { mark, also } => {
                        std::iter::once(mark).chain(also).any(|m| m.shape == shape)
                    }
                    Act::Erase { targets } => targets.iter().any(|t| t == shape),
                })
            };
            let settled = !busy(unit);
            let ours = self
                .items
                .iter_mut()
                .find(|item| item.mark.shape == unit)
                .map(|item| {
                    // Arrows follow the person's moves, so where they are now is the page's to say.
                    if element.id == item.mark.shape && settled && item.mark.kind.joins() {
                        follow(&mut item.mark, &element);
                    }
                });
            if ours.is_some() || self.seen.contains_key(&element.id) {
                self.seen.insert(element.id.clone(), element);
            }
        }
        for id in removed {
            self.seen.remove(id);
            self.forget(id);
        }
    }

    /// Hands a thing of the agent's over to the person, with everything the page drew for it.
    fn take_over(&mut self, shape: &str) {
        let Some(at) = self.items.iter().position(|i| i.mark.shape == shape) else {
            return;
        };
        let item = self.items.remove(at);
        self.names.insert(item.mark.shape.clone(), item.name);
        self.pending.retain(|pending| pending.id != shape);
        let members: Vec<String> = self
            .seen
            .values()
            .filter(|element| unit_of(element) == shape)
            .map(|element| element.id.clone())
            .collect();
        for member in members {
            if let Some(element) = self.seen.remove(&member) {
                self.keep(element);
            }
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
        if unit_of(&element) == element.id && !self.names.contains_key(&element.id) {
            let kind = things::word(&element);
            let count = self.counts.entry(kind).or_default();
            *count = count.saturating_add(1);
            self.names
                .insert(element.id.clone(), format!("{kind} {count}"));
        }
        self.elements.insert(element.id.clone(), element);
    }

    /// The pen finished these.
    pub(crate) fn finish(&mut self, shapes: &[String]) -> bool {
        let before = self.pending.len();
        self.pending.retain(|pending| !shapes.contains(&pending.id));
        before != self.pending.len()
    }

    /// The pen finishes whatever these sentences draw.
    pub(crate) fn finish_sentences(&mut self, which: impl Fn(u64) -> bool) {
        self.pending.retain(|pending| !which(pending.sentence));
    }

    /// Takes back what these sentences had not finished: a half-drawn thing goes, a half-done move
    /// goes back, and what was being erased stays. Says whether there was anything.
    pub(crate) fn drop_unfinished(&mut self, which: impl Fn(u64) -> bool) -> bool {
        let mut dropped = Vec::new();
        let mut kept = Vec::new();
        for pending in std::mem::take(&mut self.pending) {
            if which(pending.sentence) {
                dropped.push(pending);
            } else {
                kept.push(pending);
            }
        }
        self.pending = kept;
        let any = !dropped.is_empty();
        // The newest first, so that each goes back to what it was before.
        for pending in dropped.into_iter().rev() {
            match pending.undo {
                Undo::Draw(shape) => {
                    if let Some(at) = self.items.iter().position(|i| i.mark.shape == shape) {
                        let item = self.items.remove(at);
                        self.miss(&item.name, "it was stopped before it was drawn");
                    }
                    self.seen.retain(|_, element| unit_of(element) != shape);
                }
                Undo::Change(before) => {
                    for old in before {
                        if let Some(item) = self
                            .items
                            .iter_mut()
                            .find(|i| i.mark.shape == old.mark.shape)
                        {
                            *item = old;
                        }
                    }
                }
                Undo::Erase(gone) => {
                    for (at, item) in gone {
                        self.items.insert(at.min(self.items.len()), item);
                    }
                }
            }
        }
        self.loose_ends();
        any
    }

    /// An arrow to a thing that was dropped goes with it.
    fn loose_ends(&mut self) {
        let known: BTreeSet<String> = self
            .items
            .iter()
            .map(|item| item.mark.shape.clone())
            .chain(self.elements.keys().cloned())
            .collect();
        let waiting: BTreeSet<&str> = self.pending.iter().map(|p| p.id.as_str()).collect();
        let lost: Vec<String> = self
            .items
            .iter()
            .filter(|item| waiting.contains(item.mark.shape.as_str()))
            .filter(|item| {
                [&item.mark.from, &item.mark.to]
                    .into_iter()
                    .flatten()
                    .any(|end| !known.contains(end))
            })
            .map(|item| item.mark.shape.clone())
            .collect();
        self.items.retain(|item| !lost.contains(&item.mark.shape));
        self.pending.retain(|pending| !lost.contains(&pending.id));
    }
}

/// Takes an arrow's new place from the element the page drew.
fn follow(mark: &mut Mark, element: &Element) {
    let (Some(x), Some(y)) = (number_of(element, "x"), number_of(element, "y")) else {
        return;
    };
    let points: Vec<[i32; 2]> = path(element)
        .into_iter()
        .map(|(px, py)| [pixel(px - x), pixel(py - y)])
        .collect();
    if points.len() < 2 {
        return;
    }
    mark.x = pixel(x);
    mark.y = pixel(y);
    if let Some(bounds) = bounds(element) {
        mark.width = pixel(bounds.width);
        mark.height = pixel(bounds.height);
    }
    mark.points = points;
}

#[cfg(test)]
mod eval_seeing;
#[cfg(test)]
mod tests;
