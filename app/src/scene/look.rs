//! What is really on the board, and what is wrong with it.

use std::collections::BTreeMap;

use crate::domain::page::Kind;
use crate::domain::talk::{Problem, Seen, Severity};

use super::cells::cells_of;
use super::check::{Fault, check};
use super::gesture::{self, Meaning};
use super::news::{called, inside};
use super::things::{Thing, ThingKind};
use super::{Act, Point, Rect, Scene};

/// The most problems one look reports.
const MOST_PROBLEMS: usize = 40;
/// The most things one look lists.
const MOST_THINGS: usize = 200;
/// How near a thing is to be in a close-up.
const NEARBY: f64 = 160.0;

/// Each thing as it was at a look, by id.
pub(crate) type Snapshot = BTreeMap<String, Thing>;

/// What changed since the last look.
#[derive(Debug)]
pub(crate) struct Since {
    pub(crate) lines: Vec<String>,
    pub(crate) changed: Vec<String>,
    /// What had been seen before, to put back.
    pub(crate) before: Option<Snapshot>,
}

const fn meaning(meaning: &Meaning) -> &'static str {
    match meaning {
        Meaning::Circle => "drawing (guess: circle)",
        Meaning::Arrow { .. } => "drawing (guess: arrow)",
        Meaning::Line { .. } => "drawing (guess: line)",
        Meaning::Cross => "drawing (guess: cross)",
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
    let name_of = |id: &Option<String>| {
        id.as_ref()
            .and_then(|id| things.iter().find(|thing| thing.id == *id))
            .map_or_else(|| "nothing".to_owned(), |thing| thing.name.clone())
    };
    // With more than one diagram on the board, a name says which it is in.
    let several = things
        .iter()
        .filter_map(|t| t.diagram.as_ref())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        > 1;
    let shapes = things
        .iter()
        .filter(|thing| thing.kind != ThingKind::Drawing)
        .map(|thing| Seen {
            name: thing.name.clone(),
            kind: thing.kind.word(),
            by_them: !thing.mine,
            at: cells_of(thing.rect).name(),
            board_text: thing.text.as_ref().map(|t| {
                // A list reads as its heading and lines.
                let lines = thing.rows.iter().map(|r| {
                    r.strip_prefix('~')
                        .map_or_else(|| r.clone(), |r| format!("struck {r}"))
                });
                std::iter::once(t.replace('\n', " "))
                    .chain(lines)
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
            diagram: thing.diagram.clone().filter(|_| several),
            count: thing.count.clone(),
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
                at: cells_of(gesture.rect).name(),
                board_text: None,
                diagram: None,
                count: None,
                connects: None,
                around: around(things, gesture.rect, &first.id),
            })
        });
    shapes.chain(drawings).collect()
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
        let (things, problems) = self.checked();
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

    /// As `look`, listing only these, as for one diagram of several.
    pub(crate) fn look_of(&self, shapes: &[String]) -> (Vec<Seen>, Vec<Problem>, Vec<String>) {
        let (things, problems) = self.checked();
        let own: Vec<Thing> = things
            .into_iter()
            .filter(|t| shapes.contains(&t.id))
            .collect();
        let ids = own.iter().map(|t| t.id.clone()).collect();
        (listing(&own), problems, ids)
    }

    /// Everything as it is drawn, and what is wrong with it.
    fn checked(&self) -> (Vec<Thing>, Vec<Problem>) {
        let things = self.real();
        let mut absent = self.missed.clone();
        for item in &self.items {
            // What the pen has yet to draw is not a fault.
            if things.iter().any(|t| t.id == item.mark.shape)
                || self.pending.iter().any(|p| p.id == item.mark.shape)
            {
                continue;
            }
            absent.push((item.name.clone(), "the page did not draw it".to_owned()));
        }
        let mut problems: Vec<Problem> = check(&things, self.view, &absent)
            .into_iter()
            .take(MOST_PROBLEMS)
            .map(|fault| fault.problem)
            .collect();
        problems.extend(self.wide_rings(&things).into_iter().map(|f| f.problem));
        (things, problems)
    }

    /// What is wrong with `things` as the pen is to leave them, the worst first: `look`'s rules,
    /// less what they can't see.
    pub(crate) fn faults(&self, things: &[Thing]) -> Vec<Fault> {
        let mut faults = check(things, None, &[]);
        faults.extend(self.wide_rings(things));
        faults.sort_by_key(|fault| fault.problem.severity);
        faults
    }

    /// Rings that take in things they were not drawn round.
    fn wide_rings(&self, things: &[Thing]) -> Vec<Fault> {
        self.items
            .iter()
            .filter(|i| i.mark.kind == Kind::Ring && i.mark.points.is_empty())
            .filter_map(|item| {
                let ring = things.iter().find(|t| t.id == item.mark.shape)?;
                let extra: Vec<&Thing> = inside(things, ring.rect, std::slice::from_ref(&ring.id))
                    .into_iter()
                    .filter(|t| !item.around.contains(&t.id) && !t.titled)
                    .collect();
                let names: Vec<String> = extra.iter().map(|t| t.name.clone()).collect();
                (!extra.is_empty()).then(|| Fault {
                    ids: std::iter::once(ring.id.clone())
                        .chain(extra.iter().map(|t| t.id.clone()))
                        .collect(),
                    problem: Problem {
                        rule: "ring",
                        severity: Severity::Medium,
                        names: std::iter::once(ring.name.clone())
                            .chain(names.iter().cloned())
                            .collect(),
                        at: "middle",
                        what: format!("\"{}\" also holds {}", ring.name, names.join(", ")),
                        fix: "erase it, and ring only what you mean, each on its own".to_owned(),
                    },
                })
            })
            .collect()
    }

    /// What the pen has still to do, by name.
    pub(crate) fn undrawn(&self) -> Vec<String> {
        let name = |shape: &str| {
            self.items
                .iter()
                .find(|item| item.mark.shape == shape)
                .map(|item| item.name.clone())
        };
        self.pending
            .iter()
            .filter_map(|pending| match &pending.act {
                Act::Draw(mark) => name(&mark.shape),
                Act::Move { mark, .. } => name(&mark.shape).map(|n| format!("the move of {n}")),
                Act::Adjust { what, .. } => Some(format!("the change to {}", what.join(", "))),
                Act::Erase { targets } => targets
                    .first()
                    .and_then(|target| name(target))
                    .map(|n| format!("erasing {n}")),
            })
            .collect()
    }

    /// What is different from the last time this was called, whoever changed it: in words, the
    /// ids of what is new or different, and how to take this call of it back.
    pub(crate) fn since_last_look(&mut self) -> Since {
        let now: Snapshot = self
            .real()
            .into_iter()
            .map(|thing| (thing.id.clone(), thing))
            .collect();
        let before = self.looked.replace(now.clone());
        let Some(was) = &before else {
            return Since {
                lines: vec!["this is your first look".to_owned()],
                changed: now.into_keys().collect(),
                before,
            };
        };
        let mut lines: Vec<String> = was
            .iter()
            .filter(|(id, _)| !now.contains_key(*id))
            .map(|(_, was)| format!("{} is gone", called(was)))
            .collect();
        let mut changed = Vec::new();
        for (id, is) in &now {
            let name = called(is);
            let line = match was.get(id) {
                None => format!("{name} is new"),
                Some(old) if old.mine != is.mine => format!("{name} has been changed by them"),
                Some(old) if old.text != is.text => format!("{name} has new words"),
                Some(old) if old.rect != is.rect => {
                    let resized = (old.rect.width - is.rect.width).abs() > 1.0
                        || (old.rect.height - is.rect.height).abs() > 1.0;
                    let how = if resized { "changed size" } else { "moved" };
                    format!("{name} {how}")
                }
                Some(_) => continue,
            };
            lines.push(line);
            changed.push(id.clone());
        }
        let more = lines.len().saturating_sub(MOST_THINGS);
        lines.truncate(MOST_THINGS);
        if more > 0 {
            lines.push(format!("and {more} more"));
        }
        Since {
            lines,
            changed,
            before,
        }
    }

    /// The agent never got that answer, so what it last saw is what it saw before.
    pub(crate) fn unlook(&mut self, before: Option<Snapshot>) {
        self.looked = before;
    }
}
