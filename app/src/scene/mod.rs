//! What is on the board, who drew it, and what the person has done to it.
//!
//! The agent's things are kept as marks, in the order they were made. A thing the person changes
//! leaves that list and is theirs from then on, as an Excalidraw element. What the page says it
//! really drew is kept beside the marks, and `look` reads that.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::page::{Change, Element, Json, Kind, Mark, Shape, Stepped};
use crate::domain::talk::Picture;

mod allowed;
mod cells;
mod check;
#[cfg(test)]
mod crowd;
mod detour;
#[cfg(test)]
pub(crate) mod fake_page;
mod geometry;
mod gesture;
mod heap;
mod look;
mod map;
mod news;
mod own;
mod parts;
mod theirs;
mod things;

pub(crate) use cells::{CELL, Cell, Cells, SPARE, cells_of};
pub(crate) use check::{Fault, check, crossings};
#[cfg(test)]
pub(crate) use crowd::{Close, Crowded, Measure, crowded_with, measure};
pub(crate) use detour::way_round;
pub(crate) use geometry::{Point, Rect, cross, length, path_of, pixel};
pub(crate) use look::Snapshot;
pub(crate) use map::{MOST_LISTED, Mapped, Plans};
pub(crate) use news::Changes;
pub(crate) use own::{Own, given, loose_excused, own, quoted, sentence};
pub(crate) use parts::Part;
pub(crate) use theirs::Shaped;
pub(crate) use things::{Thing, ThingKind};

/// The most shapes of the person's that are kept.
const MOST_ELEMENTS: usize = 5_000;
/// The most room they may take: a board of long freehand lines fits many times over.
const MOST_WEIGHT: usize = 64 << 20;
/// The most things of the agent's that are kept.
const MOST_ITEMS: usize = 1_500;
/// The most room pasted images may take together.
const MOST_IMAGES: usize = 16 << 20;
/// The most requests that could not be drawn are remembered.
const MOST_MISSED: usize = 16;
/// The most things a stop took back that are remembered until the agent is told.
const MOST_TAKEN_BACK: usize = 16;

/// Something of the agent's and the sentence that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) mark: Mark,
    /// What the agent calls it.
    pub(crate) name: String,
    pub(crate) sentence: u64,
    /// What a ring is around, or what an arrow that isn't tied to anything goes between.
    pub(crate) around: Vec<String>,
    /// The diagram it is part of. Names are each diagram's own.
    pub(crate) diagram: Option<String>,
}

/// The most changes whose undo is followed.
const MOST_STEPS: usize = 100;

#[derive(Debug, Clone)]
struct Step {
    id: String,
    before: Vec<Mark>,
    after: Vec<Mark>,
}

/// What the pen has still to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Act {
    Draw(Mark),
    Move {
        mark: Mark,
        also: Vec<Mark>,
    },
    /// Changes to the person's shapes, and to the agent's that go with them. `what` names what
    /// of theirs changes.
    Adjust {
        changes: Vec<Change>,
        also: Vec<Mark>,
        what: Vec<String>,
    },
    Erase {
        targets: Vec<String>,
    },
}

/// How to take an unfinished action back.
#[derive(Debug, Clone)]
enum Undo {
    Draw(String),
    /// The things as they were, and who each was inside.
    Change(Vec<(Item, Option<String>)>),
    Erase,
}

#[derive(Debug, Clone)]
struct Pending {
    /// The stroke's `shape`.
    id: String,
    sentence: u64,
    act: Act,
    undo: Undo,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Scene {
    /// In the order the agent made them.
    items: Vec<Item>,
    pending: Vec<Pending>,
    /// What each thing of the agent's is inside, as it was put there.
    parents: BTreeMap<String, String>,
    /// The things the pen has still to wipe away, each with the stroke that does it. They stay
    /// among the things until it has.
    erasing: BTreeMap<String, String>,
    /// What a stop took back that the agent hasn't been told of.
    taken_back: Vec<String>,
    /// The person's shapes, and the agent's that the person has changed.
    elements: BTreeMap<String, Element>,
    /// The room `elements` take.
    weight: usize,
    /// The agent's things that the person moved or resized by hand, as a whole. Their place is
    /// theirs; their words are still the agent's.
    placed: BTreeSet<String>,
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
    /// The names in `missed` that the agent has been told of once. `look` leaves them out
    /// unless it asks for what isn't there.
    named: BTreeSet<String>,
    /// The next look is asked for what isn't there too.
    not_there: bool,
    /// What the person changed since the agent was last told.
    news: Changes,
    /// The pictures of the person's change, while they still show the board: each with its line.
    pictures: Vec<Picture>,
    /// How each thing was at the agent's last look.
    looked: Option<Snapshot>,
    /// The changes the person can undo, the newest last: each with the agent's marks that went
    /// with it, as they were and as they became.
    steps: Vec<Step>,
    /// The agent's things the person has taken off the board.
    taken_away: BTreeSet<String>,
    /// The letters the map calls things by.
    letters: map::Letters,
    /// The reasons the agent gave for things that lie on each other.
    allowed: Vec<allowed::Allowed>,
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

/// A name as the agent is told it, without the quotes round it.
fn unquoted(told: &str) -> String {
    told.trim_matches('"').to_owned()
}

/// The shape a label or a part belongs to, or the element itself. The parts of one thing are
/// named after it, `shape~1` and so on.
fn unit_of(element: &Element) -> &str {
    let id = text_of(element, "containerId").unwrap_or(&element.id);
    id.split_once('~').map_or(id, |(shape, _)| shape)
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

    /// Whether the board holds as many things of the agent's as it may.
    pub(crate) const fn full(&self) -> bool {
        self.items.len() >= MOST_ITEMS
    }

    /// Notes what a thing has been put inside.
    pub(crate) fn put_inside(&mut self, shape: &str, container: Option<&str>) {
        match container {
            Some(container) if !self.around(container).iter().any(|up| up == shape) => {
                self.parents.insert(shape.to_owned(), container.to_owned());
            }
            _ => {
                self.parents.remove(shape);
            }
        }
    }

    /// The cell of each of these that isn't a line, in one short note.
    pub(crate) fn cells_line(&self, ids: &[String]) -> Option<String> {
        if ids.is_empty() {
            return None;
        }
        let found: Vec<String> = self
            .things()
            .iter()
            .filter(|t| ids.contains(&t.id) && !t.kind.joins())
            .map(|t| {
                let name = t.name.replace('"', "'");
                format!("\"{name}\" {}", cells_of(t.rect).name())
            })
            .collect();
        (!found.is_empty()).then(|| format!("cells: {}", found.join(", ")))
    }

    /// Where a thing of the person's is, by its id.
    pub(crate) fn theirs(&self, shape: &str) -> Option<Rect> {
        self.elements.get(shape).and_then(bounds)
    }

    /// Whether the person has taken this thing of the agent's off the board.
    pub(crate) fn taken_away(&self, shape: &str) -> bool {
        self.taken_away.contains(shape) && !self.elements.contains_key(shape)
    }

    /// The words written in or on one of the person's things.
    pub(crate) fn words_of(&self, shape: &str) -> Option<String> {
        self.elements
            .values()
            .find(|e| {
                !deleted(e)
                    && (text_of(e, "containerId") == Some(shape)
                        || (e.id == shape && e.kind == "text"))
            })
            .and_then(|e| text_of(e, "originalText").or_else(|| text_of(e, "text")))
            .map(str::to_owned)
    }

    /// Whether the pen is still to wipe this away.
    pub(crate) fn erasing(&self, shape: &str) -> bool {
        self.erasing.contains_key(shape)
    }

    /// What holds a thing, then what holds that, and so on out. The thing itself is not in it.
    pub(crate) fn around(&self, shape: &str) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut at = shape;
        while let Some(parent) = self.parents.get(at) {
            if parent == shape || found.contains(parent) {
                break;
            }
            found.push(parent.clone());
            at = parent;
        }
        found
    }

    /// Puts a new thing of the agent's on the board; the pen has yet to draw it.
    pub(crate) fn draw(&mut self, item: Item) {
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
            let parent = self.parents.get(&new.shape).cloned();
            if let Some(item) = self.items.iter_mut().find(|i| i.mark.shape == new.shape) {
                before.push((item.clone(), parent));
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

    /// Changes things of the person's. All that one sentence asks goes in one stroke, so this
    /// says whether it is a new one.
    pub(crate) fn adjust(
        &mut self,
        id: String,
        sentence: u64,
        (changes, also): (Vec<Change>, Vec<Mark>),
        name: &str,
    ) -> bool {
        let mut before = Vec::new();
        for new in &also {
            let parent = self.parents.get(&new.shape).cloned();
            if let Some(item) = self.items.iter_mut().find(|i| i.mark.shape == new.shape) {
                before.push((item.clone(), parent));
                item.mark = new.clone();
            }
        }
        let open = self.pending.iter_mut().find(|pending| {
            pending.sentence == sentence && matches!(pending.act, Act::Adjust { .. })
        });
        if let Some(Pending {
            act:
                Act::Adjust {
                    changes: had,
                    also: with,
                    what,
                },
            undo: Undo::Change(undo),
            ..
        }) = open
        {
            for change in changes {
                merge(had, change);
            }
            for mark in also {
                with.retain(|m| m.shape != mark.shape);
                with.push(mark);
            }
            what.push(name.to_owned());
            // What was there before the first change is what goes back.
            before.retain(|(item, _)| !undo.iter().any(|(u, _)| u.mark.shape == item.mark.shape));
            undo.append(&mut before);
            return false;
        }
        let mut all = Vec::new();
        for change in changes {
            merge(&mut all, change);
        }
        self.pending.push(Pending {
            id,
            sentence,
            act: Act::Adjust {
                changes: all,
                also,
                what: vec![name.to_owned()],
            },
            undo: Undo::Change(before),
        });
        true
    }

    /// Whether the person put this thing of the agent's where it is.
    pub(crate) fn is_placed(&self, shape: &str) -> bool {
        self.placed.contains(shape)
    }

    /// What the pen is still to do to this shape of the person's.
    fn coming(&self, id: &str) -> Option<&Change> {
        self.pending
            .iter()
            .rev()
            .find_map(|pending| match &pending.act {
                Act::Adjust { changes, .. } => changes.iter().find(|change| change.id == id),
                _ => None,
            })
    }

    /// The person undid or redid changes: the agent's things that went with them are where they
    /// were, or where they went. Returns them, by shape.
    pub(crate) fn stepped(&mut self, stepped: &[Stepped]) -> Vec<(String, Mark)> {
        let mut moved = Vec::new();
        for one in stepped {
            let Some(step) = self.steps.iter().find(|step| step.id == one.step) else {
                continue;
            };
            let marks = if one.back { &step.before } else { &step.after };
            for mark in marks {
                if let Some(item) = self.items.iter_mut().find(|i| i.mark.shape == mark.shape) {
                    item.mark = mark.clone();
                    moved.push((mark.shape.clone(), mark.clone()));
                }
            }
        }
        moved
    }

    /// The page did not change these of the person's: they had hold of them.
    pub(crate) fn left_alone(&mut self, ids: &[String]) {
        let mut left = Vec::new();
        for id in ids {
            let words = self.words_of(id);
            if let Some(name) = words.or_else(|| self.names.get(id).cloned()) {
                left.push(format!("the change to \"{}\"", name.replace('"', "'")));
            }
        }
        for what in left {
            self.take_back(what);
        }
    }

    pub(crate) fn erase(&mut self, id: String, sentence: u64, targets: Vec<String>) {
        for target in &targets {
            self.erasing.insert(target.clone(), id.clone());
        }
        self.pending.push(Pending {
            id,
            sentence,
            act: Act::Erase { targets },
            undo: Undo::Erase,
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
        self.named.remove(name);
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
        let mut units: Vec<String> = changed.iter().map(|e| unit_of(e).to_owned()).collect();
        units.extend(removed.iter().map(|id| {
            self.elements
                .get(id)
                .or_else(|| self.seen.get(id))
                .map_or_else(|| id.clone(), |element| unit_of(element).to_owned())
        }));
        self.news_about(&units);
        for element in changed {
            let unit = unit_of(&element).to_owned();
            if self.only_placed(&unit, &element) {
                continue;
            }
            self.take_over(&unit);
            self.seen.remove(&element.id);
            self.keep(element);
        }
        for id in removed {
            if self.item(id).is_some() {
                self.take_over(id);
            }
            if self.names.contains_key(id) && self.taken_away.len() < MOST_ELEMENTS {
                self.taken_away.insert(id.clone());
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
                    Act::Adjust { also, .. } => also.iter().any(|m| m.shape == shape),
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

    /// The person only moved or resized a thing of the agent's, with its words as they were: it
    /// stays the agent's, where they put it, and they own its place from now on.
    fn only_placed(&mut self, unit: &str, element: &Element) -> bool {
        let Some(item) = self.items.iter().find(|item| item.mark.shape == unit) else {
            return false;
        };
        // Arrows follow what they join; rings and freehand lines are drawings, not boxes.
        if matches!(
            item.mark.kind,
            Kind::Arrow | Kind::Line | Kind::Ring | Kind::Path
        ) {
            return false;
        }
        let Some(old) = self.seen.get(&element.id) else {
            return false;
        };
        // Other words, or another colour, and it is theirs.
        let same = |field: &str| text_of(old, field) == text_of(element, field);
        if !same("text") || !same("backgroundColor") {
            return false;
        }
        if element.id == unit {
            let Some(rect) = bounds(element) else {
                return false;
            };
            let at = Rect::of(&item.mark);
            let moved = (rect.x - at.x).abs() >= 1.0
                || (rect.y - at.y).abs() >= 1.0
                || (rect.width - at.width).abs() >= 1.0
                || (rect.height - at.height).abs() >= 1.0;
            if !moved {
                return false;
            }
            let (x, y) = (pixel(rect.x), pixel(rect.y));
            if let Some(item) = self.items.iter_mut().find(|item| item.mark.shape == unit) {
                item.mark.x = x;
                item.mark.y = y;
                item.mark.width = pixel(rect.width);
                item.mark.height = pixel(rect.height);
            }
            // What the pen has still to do to it is done where they put it.
            for pending in &mut self.pending {
                if let Act::Move { mark, .. } = &mut pending.act
                    && mark.shape == unit
                {
                    mark.x = x;
                    mark.y = y;
                }
            }
            self.placed.insert(unit.to_owned());
        }
        self.seen.insert(element.id.clone(), element.clone());
        true
    }

    /// Hands a thing of the agent's over to the person, with everything the page drew for it.
    fn take_over(&mut self, shape: &str) {
        let Some(at) = self.items.iter().position(|i| i.mark.shape == shape) else {
            return;
        };
        let item = self.items.remove(at);
        self.placed.remove(shape);
        self.names.insert(item.mark.shape.clone(), item.name);
        self.pending.retain(|pending| pending.id != shape);
        // What they have taken hold of is no longer the pen's to wipe.
        self.erasing.remove(shape);
        for pending in &mut self.pending {
            if let Act::Erase { targets } = &mut pending.act {
                targets.retain(|target| target != shape);
            }
        }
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
        let old = self.elements.get(&element.id).map(Element::weight);
        let weight = self
            .weight
            .saturating_sub(old.unwrap_or(0))
            .saturating_add(element.weight());
        // Better the shape as it was than none at all.
        if weight > MOST_WEIGHT || (old.is_none() && self.elements.len() >= MOST_ELEMENTS) {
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
        self.done(|pending| shapes.contains(&pending.id))
    }

    /// The pen finishes whatever these sentences draw, as the tests' stand-in page does.
    #[cfg(test)]
    pub(crate) fn finish_sentences(&mut self, which: impl Fn(u64) -> bool) {
        self.done(|pending| which(pending.sentence));
    }

    fn done(&mut self, which: impl Fn(&Pending) -> bool) -> bool {
        let before = self.pending.len();
        let (done, waiting): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(which);
        self.pending = waiting;
        for pending in done {
            if let (Act::Adjust { also, .. }, Undo::Change(before)) = (&pending.act, &pending.undo)
                && !also.is_empty()
            {
                if self.steps.len() >= MOST_STEPS {
                    self.steps.remove(0);
                }
                self.steps.push(Step {
                    id: pending.id.clone(),
                    before: before.iter().map(|(item, _)| item.mark.clone()).collect(),
                    after: also.clone(),
                });
            }
            if let Act::Erase { targets } = pending.act {
                self.items
                    .retain(|item| !targets.contains(&item.mark.shape));
                for target in &targets {
                    self.erasing.remove(target);
                    self.parents.remove(target);
                    self.placed.remove(target);
                }
            }
        }
        before != self.pending.len()
    }

    /// What a sentence drew and has still to draw now belongs to another number: it is being
    /// said again.
    pub(crate) fn renumber(&mut self, from: u64, to: u64) {
        for item in self.items.iter_mut().filter(|item| item.sentence == from) {
            item.sentence = to;
        }
        for pending in self.pending.iter_mut().filter(|p| p.sentence == from) {
            pending.sentence = to;
        }
    }

    /// What the pen still has to do for this sentence.
    pub(crate) fn pending(&self, sentence: u64) -> Vec<Act> {
        self.pending
            .iter()
            .filter(|pending| pending.sentence == sentence)
            .map(|pending| pending.act.clone())
            .collect()
    }

    /// Whether the agent has a thing with this label and kind, drawn or still to be drawn.
    pub(crate) fn has_item(&self, label: &str, kind: Kind) -> bool {
        self.items.iter().any(|item| {
            item.mark.kind == kind
                && item.name.trim().eq_ignore_ascii_case(label.trim())
                && !self.erasing.contains_key(&item.mark.shape)
        })
    }

    /// The names of what these sentences have still to draw, each once.
    pub(crate) fn drawing_names(&self, which: impl Fn(u64) -> bool) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for pending in &self.pending {
            if which(pending.sentence)
                && matches!(pending.act, Act::Draw(_))
                && let Some(name) = self.name_of(&pending.id)
                && !names.contains(&name)
            {
                names.push(name);
            }
        }
        names
    }

    /// What a stop took back since the agent was last told. Told once, it is out of `look`.
    pub(crate) fn taken_back(&mut self) -> Vec<String> {
        let told = std::mem::take(&mut self.taken_back);
        for what in &told {
            self.named.insert(unquoted(what));
        }
        told
    }

    /// It was never told after all.
    pub(crate) fn still_taken_back(&mut self, held: Vec<String>) {
        for what in &held {
            self.named.remove(&unquoted(what));
        }
        let newer = std::mem::replace(&mut self.taken_back, held);
        for name in newer {
            self.take_back(name);
        }
    }

    fn take_back(&mut self, what: String) {
        if !self.taken_back.contains(&what) {
            if self.taken_back.len() >= MOST_TAKEN_BACK {
                self.taken_back.remove(0);
            }
            self.taken_back.push(what);
        }
    }

    /// The name of one of the agent's things, quoted as board text.
    fn name_of(&self, shape: &str) -> Option<String> {
        self.item(shape)
            .map(|item| format!("\"{}\"", item.name.replace('"', "'")))
    }

    /// Takes back what these sentences had not finished: a half-drawn thing goes, a half-done move
    /// goes back, and what was being erased stays. Says whether there was anything.
    pub(crate) fn drop_unfinished(&mut self, which: impl Fn(u64) -> bool) -> bool {
        self.drop_where(|pending| which(pending.sentence))
    }

    /// As `drop_unfinished`, but the moves and changes that would give the agent's own drawing
    /// more faults by going back go on to their end instead. Says which: the sentence and the
    /// strokes, for the pen to finish them.
    pub(crate) fn drop_unfinished_going_on(
        &mut self,
        which: impl Fn(u64) -> bool,
    ) -> (bool, Vec<(u64, Vec<String>)>) {
        let moves = |pending: &Pending| matches!(pending.undo, Undo::Change(_));
        let faults = |scene: &Self| own(&scene.things()).len();
        let (mut back, mut on) = (self.clone(), self.clone());
        back.drop_where(|pending| which(pending.sentence));
        on.drop_where(|pending| which(pending.sentence) && !moves(pending));
        let going: Vec<(u64, Vec<String>)> = if faults(&on) < faults(&back) {
            let mut found: Vec<(u64, Vec<String>)> = Vec::new();
            for pending in self
                .pending
                .iter()
                .filter(|p| which(p.sentence) && moves(p))
            {
                match found
                    .iter_mut()
                    .find(|(sentence, _)| *sentence == pending.sentence)
                {
                    Some((_, shapes)) => shapes.push(pending.id.clone()),
                    None => found.push((pending.sentence, vec![pending.id.clone()])),
                }
            }
            found
        } else {
            Vec::new()
        };
        let spared: Vec<&str> = going
            .iter()
            .flat_map(|(_, s)| s.iter().map(String::as_str))
            .collect();
        let any = self.drop_where(|pending| {
            which(pending.sentence) && !spared.contains(&pending.id.as_str())
        });
        (any || !going.is_empty(), going)
    }

    fn drop_where(&mut self, which: impl Fn(&Pending) -> bool) -> bool {
        let (dropped, kept): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|pending| which(pending));
        self.pending = kept;
        let any = !dropped.is_empty();
        // The newest first, so that each goes back to what it was before.
        for pending in dropped.into_iter().rev() {
            match pending.undo {
                Undo::Draw(shape) => {
                    if let Some(at) = self.items.iter().position(|i| i.mark.shape == shape) {
                        let name = self.name_of(&shape);
                        let item = self.items.remove(at);
                        self.parents.remove(&shape);
                        if let Some(name) = name {
                            self.take_back(name);
                            // Asked for and not there, until it is drawn after all.
                            self.miss(&item.name, "the person cut in before it was drawn");
                        }
                    }
                    self.seen.retain(|_, element| unit_of(element) != shape);
                }
                Undo::Change(before) => {
                    if let Act::Adjust { what, .. } = &pending.act {
                        for name in what {
                            self.take_back(format!("the change to \"{}\"", name.replace('"', "'")));
                        }
                    } else {
                        // The first is the one asked for; the rest it took with it. Arrows and
                        // rings only follow.
                        let went = before.iter().enumerate().filter(|(i, (old, _))| {
                            let kind = old.mark.kind;
                            let now = self.item(&old.mark.shape).map(|item| &item.mark);
                            *i == 0
                                || (!kind.joins()
                                    && kind != Kind::Ring
                                    && now.is_some_and(|n| (n.x, n.y) != (old.mark.x, old.mark.y)))
                        });
                        let names: Vec<String> = went
                            .filter_map(|(_, (old, _))| self.name_of(&old.mark.shape))
                            .collect();
                        for name in names {
                            self.take_back(format!("the move of {name}"));
                        }
                    }
                    for (old, parent) in before {
                        let shape = old.mark.shape.clone();
                        if let Some(item) = self.items.iter_mut().find(|i| i.mark.shape == shape) {
                            *item = old;
                            match parent {
                                Some(parent) => self.parents.insert(shape, parent),
                                None => self.parents.remove(&shape),
                            };
                        }
                    }
                }
                Undo::Erase => {
                    let spared: Vec<String> = self
                        .erasing
                        .iter()
                        .filter(|(_, stroke)| **stroke == pending.id)
                        .map(|(shape, _)| shape.clone())
                        .collect();
                    if let Some(name) = spared.first().and_then(|shape| self.name_of(shape)) {
                        self.take_back(format!("erasing {name}"));
                    }
                    for shape in spared {
                        self.erasing.remove(&shape);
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
        for shape in &lost {
            if let Some(name) = self.name_of(shape) {
                self.take_back(name);
            }
        }
        self.items.retain(|item| !lost.contains(&item.mark.shape));
        self.pending.retain(|pending| !lost.contains(&pending.id));
    }
}

/// Adds a change to the ones there are, on top of any to the same shape.
fn merge(all: &mut Vec<Change>, new: Change) {
    let Some(old) = all.iter_mut().find(|change| change.id == new.id) else {
        all.push(new);
        return;
    };
    old.at = new.at.or(old.at);
    old.size = new.size.or(old.size);
    old.colour = new.colour.or(old.colour);
    old.text = new.text.or_else(|| old.text.take());
    old.points = new.points.or_else(|| old.points.take());
    old.ends = new.ends.or_else(|| old.ends.take());
    old.erase |= new.erase;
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
