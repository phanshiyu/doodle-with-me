//! The board as a list of things with names, whoever made them.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::page::{Element, Form, Head, Json, Kind, Mark};

use super::map::ends_said;
use super::{
    Item, Point, Rect, Scene, bounds, deleted, number_of, path, path_of, text_of, unit_of,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThingKind {
    Box,
    Circle,
    Diamond,
    Text,
    Arrow,
    Line,
    Ring,
    /// Freehand.
    Drawing,
    Image,
    Frame,
    /// A freehand stroke of the agent's.
    Path,
}

impl ThingKind {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Circle => "circle",
            Self::Diamond => "diamond",
            Self::Text => "text",
            Self::Arrow => "arrow",
            Self::Line => "line",
            Self::Ring => "ring",
            Self::Drawing => "drawing",
            Self::Image => "image",
            Self::Frame => "frame",
            Self::Path => "path",
        }
    }

    /// Takes up room that nothing else should lie on.
    pub(crate) const fn solid(self) -> bool {
        matches!(
            self,
            Self::Box | Self::Circle | Self::Diamond | Self::Text | Self::Image
        )
    }

    pub(crate) const fn joins(self) -> bool {
        matches!(self, Self::Arrow | Self::Line)
    }
}

impl From<Kind> for ThingKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Box => Self::Box,
            Kind::Circle => Self::Circle,
            Kind::Diamond => Self::Diamond,
            Kind::Text => Self::Text,
            Kind::Arrow => Self::Arrow,
            Kind::Line => Self::Line,
            Kind::Ring => Self::Ring,
            Kind::Path => Self::Path,
        }
    }
}

/// Whether an arrow has a head where it starts, and where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Heads {
    pub(crate) tail: bool,
    pub(crate) head: bool,
}

/// One thing on the board.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Thing {
    pub(crate) id: String,
    /// Unique among the things.
    pub(crate) name: String,
    pub(crate) kind: ThingKind,
    pub(crate) rect: Rect,
    /// Still the agent's.
    pub(crate) mine: bool,
    /// The words in or on it.
    pub(crate) text: Option<String>,
    /// Where an arrow or line starts and ends, or a freehand stroke goes.
    pub(crate) path: Vec<Point>,
    /// What an arrow or line is tied to.
    pub(crate) ends: [Option<String>; 2],
    /// It has no background, so things may be inside it.
    pub(crate) hollow: bool,
    /// Its words are at the top, because things are inside.
    pub(crate) titled: bool,
    /// What it has been put inside, the nearest first.
    pub(crate) inside: Vec<String>,
    /// How large its words are written, where it has words in or on it.
    pub(crate) label: Option<Label>,
    /// The diagram it is part of.
    pub(crate) diagram: Option<String>,
    /// How many it stands for.
    pub(crate) count: Option<String>,
    /// The lines under its title.
    pub(crate) rows: Vec<String>,
    /// The shape it is drawn as, when that says what it is.
    pub(crate) form: Option<Form>,
    pub(crate) heads: Heads,
    /// What a ring was drawn round.
    pub(crate) about: Vec<String>,
}

/// What an arrow or line joins: what it is tied to, or what it was said to go between.
fn ends_of(item: &Item) -> [Option<String>; 2] {
    let mark = &item.mark;
    let said = |n: usize| item.around.get(n).or_else(|| item.around.first()).cloned();
    if mark.kind.joins() && !item.around.is_empty() {
        return [said(0), said(1)];
    }
    [mark.from.clone(), mark.to.clone()]
}

/// Whether the mark has a head that points, at its start and at its end.
const fn heads(mark: &Mark) -> Heads {
    let tail = matches!(mark.tail, Some(Head::Arrow | Head::Dot));
    let head = match mark.head {
        Some(head) => matches!(head, Head::Arrow | Head::Dot),
        None => matches!(mark.kind, Kind::Arrow),
    };
    Heads { tail, head }
}

/// As `heads`, for a line or arrow of the person's.
fn their_heads(element: &Element) -> Heads {
    let at = |field: &str, otherwise: bool| match element.rest.get(field) {
        Some(Json::Text(_)) => true,
        Some(_) => false,
        None => otherwise,
    };
    Heads {
        tail: at("startArrowhead", false),
        head: at("endArrowhead", element.kind == "arrow"),
    }
}

/// The room words take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Label {
    pub(crate) rect: Rect,
    pub(crate) size: f64,
}

/// The sizes the page starts writing at, in a shape and on an arrow.
const IN_SHAPE: f64 = 28.0;
const ON_ARROW: f64 = 20.0;
/// How wide a letter is, as a part of the size.
const LETTER: f64 = 0.5;

/// The middle of the points of a way, as a place with no size.
fn middle(way: &[Point]) -> Rect {
    let at = |i: usize| way.get(i).copied().unwrap_or_default();
    let ((left, top), (right, bottom)) = (at(way.len().saturating_sub(1) / 2), at(way.len() / 2));
    Rect::new(
        f64::midpoint(left, right),
        f64::midpoint(top, bottom),
        0.0,
        0.0,
    )
}

/// Where the page will write `words` on a thing it has not drawn yet, at `font` if the mark asks
/// for a size.
fn planned(words: &str, kind: ThingKind, rect: Rect, titled: bool, font: Option<u16>) -> Label {
    let longest = words.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    let letters = f64::from(u16::try_from(longest).unwrap_or(u16::MAX));
    let lines = f64::from(u16::try_from(words.lines().count().max(1)).unwrap_or(u16::MAX));
    let usual = if kind.joins() { ON_ARROW } else { IN_SHAPE };
    let full = font.map_or(usual, f64::from);
    let room = match kind {
        ThingKind::Circle => rect.width.mul_add(std::f64::consts::FRAC_1_SQRT_2, -10.0),
        ThingKind::Diamond => rect.width.mul_add(0.5, -10.0),
        ThingKind::Arrow | ThingKind::Line => f64::INFINITY,
        _ => rect.width - 12.0,
    };
    let size = full.min(room.max(1.0) / (letters * LETTER).max(1.0));
    let (width, height) = (letters * LETTER * size, size * 1.25 * lines);
    let (cx, cy) = rect.centre();
    let top = if titled {
        rect.y + 10.0
    } else {
        cy - height / 2.0
    };
    Label {
        rect: Rect::new(cx - width / 2.0, top, width, height),
        size,
    }
}

/// The words written in or on each shape, by the shape's id.
type Words<'a> = BTreeMap<&'a str, &'a Element>;

fn words_of(of: &BTreeMap<String, Element>) -> Words<'_> {
    of.values()
        .filter(|element| !deleted(element))
        .filter_map(|element| Some((text_of(element, "containerId")?, element)))
        .collect()
}

/// The most of one thing's words the board carries about: far more than is ever quoted, and
/// little enough that reading a board of long notes costs nothing.
const MOST_HELD: usize = 2_000;

fn held(words: &str) -> String {
    words.chars().take(MOST_HELD).collect()
}

fn said(label: &Element) -> Option<String> {
    text_of(label, "originalText")
        .or_else(|| text_of(label, "text"))
        .map(held)
}

/// What an element of the person's is called before it is numbered.
pub(super) fn word(element: &Element) -> &'static str {
    kind_of(element).word()
}

fn kind_of(element: &Element) -> ThingKind {
    match element.kind.as_str() {
        "rectangle" => ThingKind::Box,
        "ellipse" => ThingKind::Circle,
        "diamond" => ThingKind::Diamond,
        "text" => ThingKind::Text,
        "arrow" => ThingKind::Arrow,
        "line" => ThingKind::Line,
        "image" => ThingKind::Image,
        "frame" | "magicframe" => ThingKind::Frame,
        _ => ThingKind::Drawing,
    }
}

fn bound(element: &Element, end: &str) -> Option<String> {
    match element.rest.get(end)? {
        Json::Map(binding) => match binding.get("elementId") {
            Some(Json::Text(id)) => Some(id.clone()),
            _ => None,
        },
        _ => None,
    }
}

impl Scene {
    fn their_thing(&self, element: &Element, words: &Words<'_>) -> Option<Thing> {
        if unit_of(element) != element.id {
            return None;
        }
        let mut rect = bounds(element)?;
        // Where the pen is about to have put it.
        let coming = self.coming(&element.id);
        if coming.is_some_and(|change| change.erase) {
            return None;
        }
        if let Some([x, y]) = coming.and_then(|change| change.at) {
            rect.x += f64::from(x) - number_of(element, "x").unwrap_or(0.0);
            rect.y += f64::from(y) - number_of(element, "y").unwrap_or(0.0);
        }
        if let Some([width, height]) = coming.and_then(|change| change.size) {
            (rect.width, rect.height) = (f64::from(width), f64::from(height));
        }
        let kind = kind_of(element);
        let text = if kind == ThingKind::Text {
            said(element)
        } else {
            words.get(element.id.as_str()).copied().and_then(said)
        };
        let given = self.names.get(&element.id).cloned().unwrap_or_default();
        // Its own words name it best.
        let name = text
            .as_ref()
            .map(|text| {
                text.split_whitespace()
                    .take(12)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|text| !text.is_empty())
            .map_or(given, |text| text.chars().take(40).collect());
        Some(Thing {
            id: element.id.clone(),
            name,
            kind,
            rect,
            mine: false,
            text,
            path: path(element),
            ends: [bound(element, "startBinding"), bound(element, "endBinding")],
            hollow: !matches!(text_of(element, "backgroundColor"), Some(colour) if colour != "transparent"),
            titled: false,
            inside: Vec::new(),
            label: None,
            diagram: None,
            count: None,
            rows: Vec::new(),
            form: None,
            heads: their_heads(element),
            about: Vec::new(),
        })
    }

    /// Everything, the agent's first, as the agent planned it. What is about to be wiped is left
    /// out: nothing is to be put by it or joined to it.
    pub(crate) fn things(&self) -> Vec<Thing> {
        self.every(false)
    }

    /// As `things`, and what is about to be wiped too.
    pub(super) fn every(&self, erasing: bool) -> Vec<Thing> {
        let mine = self
            .items
            .iter()
            .filter(|item| erasing || !self.erasing.contains_key(&item.mark.shape))
            .map(|item| {
                let mark = &item.mark;
                Thing {
                    id: mark.shape.clone(),
                    name: item.name.replace('\n', " "),
                    kind: mark.kind.into(),
                    rect: Rect::of(mark),
                    mine: true,
                    text: (!mark.label.is_empty()).then(|| mark.label.clone()),
                    path: path_of(mark),
                    ends: ends_of(item),
                    hollow: mark.kind == Kind::Ring,
                    titled: mark.titled,
                    inside: self.around(&mark.shape),
                    label: (!mark.label.is_empty() && mark.kind != Kind::Text).then(|| {
                        // An arrow's words are written in the middle of its way.
                        let at = if mark.kind.joins() {
                            middle(&path_of(mark))
                        } else {
                            Rect::of(mark)
                        };
                        planned(&mark.label, mark.kind.into(), at, mark.titled, mark.font)
                    }),
                    diagram: item.diagram.clone(),
                    count: mark.count.clone(),
                    rows: mark.rows.clone(),
                    form: mark.form,
                    heads: heads(mark),
                    about: if mark.kind == Kind::Ring {
                        item.around.clone()
                    } else {
                        Vec::new()
                    },
                }
            });
        let words = words_of(&self.elements);
        let theirs = self
            .elements
            .values()
            .filter_map(|element| self.their_thing(element, &words));
        unique(mine.chain(theirs).collect())
    }

    /// Everything, as the page says it really is. A thing of the agent's that the page has not
    /// drawn is left out.
    pub(super) fn real(&self) -> Vec<Thing> {
        let words = words_of(&self.seen);
        self.every(true)
            .into_iter()
            .filter_map(|mut thing| {
                if !thing.mine {
                    return Some(thing);
                }
                let element = self.seen.get(&thing.id)?;
                thing.rect = bounds(element)?;
                thing.path = path(element);
                if thing.kind.joins() {
                    let [from, to] = [bound(element, "startBinding"), bound(element, "endBinding")];
                    let [logical_from, logical_to] = thing.ends;
                    thing.ends = [from.or(logical_from), to.or(logical_to)];
                }
                if thing.kind != ThingKind::Text {
                    let label = words.get(thing.id.as_str()).copied();
                    thing.text = label.and_then(said);
                    thing.label = label.and_then(|label| {
                        Some(Label {
                            rect: bounds(label)?,
                            size: number_of(label, "fontSize").unwrap_or(IN_SHAPE),
                        })
                    });
                }
                Some(thing)
            })
            .collect()
    }

    /// The newest thing called, or reading, `name`. The agent's come before the person's.
    pub(crate) fn find(&self, name: &str) -> Option<Thing> {
        let wanted = name.trim().to_lowercase();
        let things = self.things();
        let same = |text: &str| text.trim().to_lowercase() == wanted;
        let named = |mine: bool| {
            things
                .iter()
                .rev()
                .find(|thing| thing.mine == mine && same(&thing.name))
                .or_else(|| {
                    things
                        .iter()
                        .rev()
                        .find(|thing| thing.mine == mine && thing.text.as_deref().is_some_and(same))
                })
        };
        named(true)
            .or_else(|| named(false))
            .cloned()
            .or_else(|| self.lettered(name))
    }

    /// What the map's letter, or `a>b` for an arrow, stands for. Names are not looked at.
    pub(crate) fn lettered(&self, name: &str) -> Option<Thing> {
        let things = self.things();
        if let Some(id) = self.letters.id_of(name) {
            return things.into_iter().find(|t| t.id == id);
        }
        let (from, to) = ends_said(name)?;
        let (from, to) = (self.letters.id_of(from)?, self.letters.id_of(to)?);
        things.into_iter().rev().find(|t| {
            let [a, b] = &t.ends;
            let (a, b) = (a.as_deref(), b.as_deref());
            t.kind.joins() && ((a, b) == (Some(from), Some(to)) || (b, a) == (Some(from), Some(to)))
        })
    }
}

/// Gives the second of two equal names a number that no other has. Each diagram has names of its
/// own.
fn unique(mut things: Vec<Thing>) -> Vec<Thing> {
    let key = |t: &Thing, name: &str| (t.diagram.clone(), name.to_lowercase());
    let mut taken: BTreeSet<(Option<String>, String)> =
        things.iter().map(|t| key(t, &t.name)).collect();
    let mut seen: BTreeSet<(Option<String>, String)> = BTreeSet::new();
    let mut next: BTreeMap<(Option<String>, String), u32> = BTreeMap::new();
    for thing in &mut things {
        let name = key(thing, &thing.name);
        if seen.insert(name.clone()) {
            continue;
        }
        let count = next.entry(name).or_insert(1);
        loop {
            *count = count.saturating_add(1);
            let numbered = format!("{} {count}", thing.name);
            if taken.insert(key(thing, &numbered)) {
                thing.name = numbered;
                break;
            }
        }
    }
    things
}
