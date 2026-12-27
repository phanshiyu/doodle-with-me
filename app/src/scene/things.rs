//! The board as a list of things with names, whoever made them.

use std::collections::BTreeMap;

use crate::domain::page::{Element, Json, Kind};

use super::{Point, Rect, Scene, bounds, deleted, number_of, path, path_of, text_of, unit_of};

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
    /// How large its words are written, where it has words in or on it.
    pub(crate) label: Option<Label>,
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

/// Where the page will write `words` on a thing it has not drawn yet.
fn planned(words: &str, kind: ThingKind, rect: Rect, titled: bool) -> Label {
    let letters = f64::from(u16::try_from(words.chars().count()).unwrap_or(u16::MAX));
    let full = if kind.joins() { ON_ARROW } else { IN_SHAPE };
    let room = match kind {
        ThingKind::Circle => rect.width.mul_add(std::f64::consts::FRAC_1_SQRT_2, -10.0),
        ThingKind::Diamond => rect.width.mul_add(0.5, -10.0),
        ThingKind::Arrow | ThingKind::Line => f64::INFINITY,
        _ => rect.width - 12.0,
    };
    let size = full.min(room.max(1.0) / (letters * LETTER).max(1.0));
    let (width, height) = (letters * LETTER * size, size * 1.25);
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
    /// The words in or on a shape, from the elements in `of`.
    fn words_in(of: &BTreeMap<String, Element>, shape: &str) -> Option<String> {
        of.values()
            .find(|element| !deleted(element) && text_of(element, "containerId") == Some(shape))
            .and_then(|element| {
                text_of(element, "originalText").or_else(|| text_of(element, "text"))
            })
            .map(str::to_owned)
    }

    fn their_thing(&self, element: &Element) -> Option<Thing> {
        if unit_of(element) != element.id {
            return None;
        }
        let rect = bounds(element)?;
        let kind = kind_of(element);
        let text = if kind == ThingKind::Text {
            text_of(element, "originalText")
                .or_else(|| text_of(element, "text"))
                .map(str::to_owned)
        } else {
            Self::words_in(&self.elements, &element.id)
        };
        let given = self.names.get(&element.id).cloned().unwrap_or_default();
        // Its own words name it best.
        let name = text
            .as_ref()
            .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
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
            label: None,
        })
    }

    /// Everything, the agent's first, as the agent planned it.
    pub(crate) fn things(&self) -> Vec<Thing> {
        let mine = self.items.iter().map(|item| {
            let mark = &item.mark;
            Thing {
                id: mark.shape.clone(),
                name: item.name.clone(),
                kind: mark.kind.into(),
                rect: Rect::of(mark),
                mine: true,
                text: (!mark.label.is_empty()).then(|| mark.label.clone()),
                path: path_of(mark),
                ends: [mark.from.clone(), mark.to.clone()],
                hollow: mark.kind == Kind::Ring,
                titled: mark.titled,
                label: (!mark.label.is_empty() && mark.kind != Kind::Text)
                    .then(|| planned(&mark.label, mark.kind.into(), Rect::of(mark), mark.titled)),
            }
        });
        let theirs = self
            .elements
            .values()
            .filter_map(|element| self.their_thing(element));
        unique(mine.chain(theirs).collect())
    }

    /// Everything, as the page says it really is. A thing of the agent's that the page has not
    /// drawn is left out.
    pub(super) fn real(&self) -> Vec<Thing> {
        let planned = self.things();
        planned
            .into_iter()
            .filter_map(|mut thing| {
                if !thing.mine {
                    return Some(thing);
                }
                let element = self.seen.get(&thing.id)?;
                thing.rect = bounds(element)?;
                thing.path = path(element);
                if thing.kind.joins() {
                    thing.ends = [bound(element, "startBinding"), bound(element, "endBinding")];
                }
                if thing.kind != ThingKind::Text {
                    thing.text = Self::words_in(&self.seen, &thing.id);
                    thing.label = self
                        .seen
                        .values()
                        .find(|label| text_of(label, "containerId") == Some(&thing.id))
                        .and_then(|label| {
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
        named(true).or_else(|| named(false)).cloned()
    }
}

/// Gives the second of two equal names a number.
fn unique(mut things: Vec<Thing>) -> Vec<Thing> {
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    for thing in &mut things {
        let count = seen.entry(thing.name.to_lowercase()).or_default();
        *count = count.saturating_add(1);
        if *count > 1 {
            thing.name = format!("{} {count}", thing.name);
        }
    }
    things
}
