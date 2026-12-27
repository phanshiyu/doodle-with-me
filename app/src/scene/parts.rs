//! Which parts of the board a picture has to show for some things to make sense, and what to say
//! about each.

use super::news::{called, everything, region};
use super::things::{Thing, ThingKind};
use super::{Rect, Scene};

/// The most small pictures one telling carries.
const MOST_PARTS: usize = 3;
/// Past this share of the whole board, one picture of all of it costs no more to read.
const MOST_SHARE: f64 = 0.5;
/// How near a thing has to be to count as touching; further for a stroke drawn by hand.
const TOUCHING: f64 = 40.0;
const POINTED_AT: f64 = 70.0;
/// The most names a picture's line lists.
const MOST_NAMED: usize = 6;

/// One picture to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    /// What to draw in it. Empty means the whole board.
    pub(crate) only: Vec<String>,
    /// Where it is and what is in it, for the agent.
    pub(crate) line: String,
}

/// A thing with what it touches, points at and sits inside.
fn context(things: &[Thing], thing: &Thing) -> Rect {
    let reach = if thing.kind == ThingKind::Drawing {
        POINTED_AT
    } else {
        TOUCHING
    };
    let near = thing.rect.grown(reach);
    things
        .iter()
        .filter(|other| {
            let joined = thing.ends.iter().flatten().any(|end| *end == other.id);
            let holds = other.rect.contains(thing.rect);
            let touches = other.kind.solid() && other.rect.touches(near, 0.0);
            joined || holds || touches
        })
        .fold(thing.rect, |all, other| all.union(other.rect))
}

/// Joins the areas that touch, and then the closest ones, until there are few enough.
fn merged(mut areas: Vec<Rect>) -> Vec<Rect> {
    let area = |rect: Rect| rect.width.max(1.0) * rect.height.max(1.0);
    loop {
        let mut best: Option<(usize, usize, f64)> = None;
        for (i, a) in areas.iter().enumerate() {
            for (j, b) in areas.iter().enumerate().skip(i.saturating_add(1)) {
                let grows = area(a.union(*b)) - area(*a) - area(*b);
                let grows = if a.touches(*b, TOUCHING) {
                    f64::NEG_INFINITY
                } else {
                    grows
                };
                if best.is_none_or(|(_, _, least)| grows < least) {
                    best = Some((i, j, grows));
                }
            }
        }
        match best {
            Some((i, j, grows)) if grows == f64::NEG_INFINITY || areas.len() > MOST_PARTS => {
                let other = areas.remove(j);
                if let Some(first) = areas.get_mut(i) {
                    *first = first.union(other);
                }
            }
            _ => return areas,
        }
    }
}

fn whole() -> Vec<Part> {
    vec![Part {
        only: Vec::new(),
        line: "The whole board.".to_owned(),
    }]
}

impl Scene {
    /// The pictures that show the things with these ids. None when none of them is there.
    pub(crate) fn parts(&self, changed: &[String]) -> Vec<Part> {
        let things = self.things();
        let areas: Vec<Rect> = things
            .iter()
            .filter(|thing| changed.contains(&thing.id))
            .map(|thing| context(&things, thing))
            .collect();
        if areas.is_empty() {
            return Vec::new();
        }
        let areas = merged(areas);
        let all = everything(&things);
        let shown: f64 = areas.iter().map(|r| r.width * r.height).sum();
        if shown > all.width * all.height * MOST_SHARE {
            return whole();
        }
        areas
            .into_iter()
            .map(|area| {
                let inside: Vec<&Thing> = things
                    .iter()
                    .filter(|thing| area.grown(1.0).contains(thing.rect))
                    .collect();
                let mut names: Vec<String> = inside
                    .iter()
                    .filter(|t| !t.kind.joins() && t.kind != ThingKind::Drawing)
                    .take(MOST_NAMED)
                    .map(|t| called(t))
                    .collect();
                if names.is_empty() {
                    names.push("a drawing of theirs".to_owned());
                }
                Part {
                    only: inside.iter().map(|t| t.id.clone()).collect(),
                    line: format!(
                        "Picture of the {}: {}.",
                        region(all, area),
                        names.join(", ")
                    ),
                }
            })
            .collect()
    }
}
