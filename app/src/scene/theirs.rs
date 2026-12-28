//! What of the person's moves as one thing, and where each shape of it is now.

use std::collections::BTreeSet;

use crate::domain::page::{Element, Json};

use super::{Rect, Scene, bounds, deleted, number_of, text_of};

/// One shape of the person's as a change finds it: its own `x` and `y`, which for a line are
/// where it starts, and its width and height.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shaped {
    pub(crate) id: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// The group a shape is in, the outermost one.
fn group(element: &Element) -> Option<&str> {
    match element.rest.get("groupIds")? {
        Json::List(groups) => match groups.last()? {
            Json::Text(group) => Some(group),
            _ => None,
        },
        _ => None,
    }
}

/// Strokes of a hand, which make a sketch when they touch.
fn stroke(element: &Element) -> bool {
    matches!(element.kind.as_str(), "freedraw" | "line")
}

impl Scene {
    pub(crate) fn locked(&self, id: &str) -> bool {
        matches!(
            self.elements.get(id).and_then(|e| e.rest.get("locked")),
            Some(Json::Bool(true))
        )
    }

    /// Every shape that goes where this one of the person's goes: its group, what is in it when
    /// it is a frame, and the rest of the sketch when it is a freehand stroke. Words written in
    /// a shape are not listed, as they follow it.
    pub(crate) fn unit_of_theirs(&self, id: &str) -> Vec<Shaped> {
        let shown = || {
            self.elements
                .values()
                .filter(|e| !deleted(e) && text_of(e, "containerId").is_none())
        };
        let Some(first) = shown().find(|e| e.id == id) else {
            return Vec::new();
        };
        let mut ids = BTreeSet::from([first.id.as_str()]);
        loop {
            let held: Vec<&Element> = shown().filter(|e| ids.contains(e.id.as_str())).collect();
            let more: Vec<&str> = shown()
                .filter(|e| !ids.contains(e.id.as_str()))
                .filter(|e| {
                    held.iter().any(|h| {
                        let grouped = group(h).is_some() && group(h) == group(e);
                        let framed = text_of(e, "frameId") == Some(h.id.as_str());
                        let sketched = stroke(h)
                            && stroke(e)
                            && group(h).is_none()
                            && bounds(h)
                                .zip(bounds(e))
                                .is_some_and(|(a, b)| a.touches(b, 8.0));
                        grouped || framed || sketched
                    })
                })
                .map(|e| e.id.as_str())
                .collect();
            if more.is_empty() {
                break;
            }
            ids.extend(more);
        }
        ids.into_iter().filter_map(|id| self.part(id)).collect()
    }

    /// A shape where it is, or where the pen is about to have put it.
    fn part(&self, id: &str) -> Option<Shaped> {
        let element = self.elements.get(id)?;
        let coming = self.coming(id);
        let number = |field| number_of(element, field).unwrap_or(0.0);
        let [x, y] = coming
            .and_then(|change| change.at)
            .map_or_else(|| [number("x"), number("y")], |at| at.map(f64::from));
        let [width, height] = coming.and_then(|change| change.size).map_or_else(
            || [number("width"), number("height")],
            |size| size.map(f64::from),
        );
        Some(Shaped {
            id: id.to_owned(),
            x,
            y,
            width,
            height,
        })
    }

    /// The room the whole unit takes.
    pub(crate) fn room_of_theirs(&self, parts: &[Shaped]) -> Option<Rect> {
        parts
            .iter()
            .filter_map(|part| {
                let element = self.elements.get(&part.id)?;
                let at = bounds(element)?;
                let dx = part.x - number_of(element, "x").unwrap_or(0.0);
                let dy = part.y - number_of(element, "y").unwrap_or(0.0);
                Some(Rect::new(at.x + dx, at.y + dy, at.width, at.height))
            })
            .reduce(Rect::union)
    }
}
