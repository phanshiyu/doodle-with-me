//! What is really on the board, and what is wrong with it.

use std::collections::BTreeMap;

use crate::domain::talk::{Problem, Seen};

use super::check::check;
use super::gesture::{self, Meaning};
use super::news::{called, everything, inside, region};
use super::things::{Thing, ThingKind};
use super::{Point, Rect, Scene};

/// The most things one look lists.
const MOST_THINGS: usize = 200;
/// How near a thing is to be in a close-up.
const NEARBY: f64 = 160.0;

/// Each thing as it was at a look, by id.
pub(super) type Snapshot = BTreeMap<String, Thing>;

const fn meaning(meaning: &Meaning) -> &'static str {
    match meaning {
        Meaning::Circle => "circle drawn by hand",
        Meaning::Arrow { .. } => "arrow drawn by hand",
        Meaning::Line { .. } => "line drawn by hand",
        Meaning::Cross => "cross drawn by hand",
        Meaning::Drawing => "drawing",
    }
}

fn freehand(things: &[Thing]) -> Vec<Vec<Point>> {
    things
        .iter()
        .filter(|thing| thing.kind == ThingKind::Drawing)
        .map(|thing| thing.path.clone())
        .collect()
}

/// The names of what a rectangle surrounds or touches.
fn around(things: &[Thing], rect: Rect, but: &str) -> Vec<String> {
    let but = [but.to_owned()];
    let held = inside(things, rect, &but);
    let touched = things.iter().filter(|thing| {
        thing.kind.solid() && thing.rect.touches(rect, 4.0) && !thing.rect.contains(rect)
    });
    let mut names: Vec<String> = held.into_iter().map(|thing| thing.name.clone()).collect();
    for thing in touched {
        if !names.contains(&thing.name) {
            names.push(thing.name.clone());
        }
    }
    names
}

fn listing(things: &[Thing]) -> Vec<Seen> {
    let all = everything(things);
    let name_of = |id: &Option<String>| {
        id.as_ref()
            .and_then(|id| things.iter().find(|thing| thing.id == *id))
            .map_or_else(|| "nothing".to_owned(), |thing| thing.name.clone())
    };
    let shapes = things
        .iter()
        .filter(|thing| thing.kind != ThingKind::Drawing)
        .map(|thing| Seen {
            name: thing.name.clone(),
            kind: thing.kind.word(),
            by_them: !thing.mine,
            at: region(all, thing.rect),
            board_text: thing.text.clone(),
            connects: thing.kind.joins().then(|| {
                let [from, to] = &thing.ends;
                [name_of(from), name_of(to)]
            }),
            around: if thing.kind == ThingKind::Ring {
                around(things, thing.rect, &thing.id)
            } else {
                Vec::new()
            },
        });
    let drawings = gesture::read(&freehand(things))
        .into_iter()
        .filter_map(|gesture| {
            let first = things.iter().find(|thing| {
                thing.kind == ThingKind::Drawing && gesture.rect.holds(thing.rect.centre())
            })?;
            Some(Seen {
                name: first.name.clone(),
                kind: meaning(&gesture.meaning),
                by_them: true,
                at: region(all, gesture.rect),
                board_text: None,
                connects: None,
                around: around(things, gesture.rect, &first.id),
            })
        });
    shapes.chain(drawings).take(MOST_THINGS).collect()
}

/// A thing and its neighbours: what is joined to it, and what is close by.
fn close(things: &[Thing], middle: &Thing) -> Vec<Thing> {
    let joined = |id: &str| {
        things.iter().any(|arrow| {
            let ends: Vec<&str> = arrow.ends.iter().flatten().map(String::as_str).collect();
            ends.contains(&id) && ends.contains(&middle.id.as_str())
        })
    };
    let near: Vec<&str> = things
        .iter()
        .filter(|t| {
            t.id == middle.id
                || joined(&t.id)
                || (!t.kind.joins() && t.rect.touches(middle.rect, NEARBY))
        })
        .map(|t| t.id.as_str())
        .collect();
    things
        .iter()
        .filter(|t| {
            let ends: Vec<&str> = t.ends.iter().flatten().map(String::as_str).collect();
            near.contains(&t.id.as_str())
                || (t.kind.joins() && !ends.is_empty() && ends.iter().all(|e| near.contains(e)))
        })
        .cloned()
        .collect()
}

impl Scene {
    /// The board as it really is: what is on it, and what is wrong. With `at`, the list is of that
    /// thing and its neighbours, and their ids come too.
    pub(crate) fn look(&self, at: Option<&str>) -> (Vec<Seen>, Vec<Problem>, Vec<String>) {
        let things = self.real();
        let mut absent = self.missed.clone();
        for item in &self.items {
            if things.iter().any(|t| t.id == item.mark.shape) {
                continue;
            }
            let why = if self.pending.iter().any(|p| p.id == item.mark.shape) {
                "it is not drawn yet"
            } else {
                "the page did not draw it"
            };
            absent.push((item.name.clone(), why.to_owned()));
        }
        let problems = check(&things, self.view, &absent)
            .into_iter()
            .map(|fault| fault.problem)
            .collect();
        let middle = at
            .and_then(|name| self.find(name))
            .and_then(|found| things.iter().find(|t| t.id == found.id));
        match middle {
            Some(middle) => {
                let near = close(&things, middle);
                let ids = near.iter().map(|t| t.id.clone()).collect();
                (listing(&near), problems, ids)
            }
            None => (listing(&things), problems, Vec::new()),
        }
    }

    /// What is different from the last time this was called, whoever changed it.
    pub(crate) fn since_last_look(&mut self) -> Vec<String> {
        let now: Snapshot = self
            .real()
            .into_iter()
            .map(|thing| (thing.id.clone(), thing))
            .collect();
        let Some(before) = self.looked.replace(now.clone()) else {
            return vec!["this is your first look".to_owned()];
        };
        let gone = before
            .iter()
            .filter(|(id, _)| !now.contains_key(*id))
            .map(|(_, was)| format!("{} is gone", called(was)));
        let changed = now.iter().filter_map(|(id, is)| {
            let Some(was) = before.get(id) else {
                return Some(format!("{} is new", called(is)));
            };
            let name = called(is);
            if was.mine != is.mine {
                Some(format!("{name} has been changed by them"))
            } else if was.text != is.text {
                Some(format!("{name} has new words"))
            } else if was.rect != is.rect {
                let how = if (was.rect.width - is.rect.width).abs() > 1.0
                    || (was.rect.height - is.rect.height).abs() > 1.0
                {
                    "changed size"
                } else {
                    "moved"
                };
                Some(format!("{name} {how}"))
            } else {
                None
            }
        });
        gone.chain(changed).take(MOST_THINGS).collect()
    }
}
