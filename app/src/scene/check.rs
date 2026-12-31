//! What is wrong with a board, by plain code. A pure function, run on the plan before the pen
//! moves and on what the page says it drew.

use crate::domain::talk::{Problem, Severity};

use super::crowd::{self, crowded_by_agent};
use super::gesture::{self, Meaning};
use super::news::{called, everything, quoted, region};
use super::things::{Thing, ThingKind};
use super::{Point, Rect};

/// Words smaller than this can't be read.
const SMALLEST_WORDS: f64 = 14.0;
/// How far two things have to run into each other to count.
const SLACK: f64 = 3.0;

/// A problem and which things it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fault {
    pub(crate) problem: Problem,
    pub(crate) ids: Vec<String>,
}

struct Found<'a> {
    things: &'a [Thing],
    all: Rect,
    faults: Vec<Fault>,
}

impl Found<'_> {
    fn add(
        &mut self,
        rule: &'static str,
        severity: Severity,
        about: &[&Thing],
        what: String,
        fix: String,
    ) {
        let at = about
            .first()
            .map_or("middle", |thing| region(self.all, thing.rect));
        self.faults.push(Fault {
            problem: Problem {
                rule,
                severity,
                names: about.iter().map(|thing| thing.name.clone()).collect(),
                at,
                what,
                fix,
            },
            ids: about.iter().map(|thing| thing.id.clone()).collect(),
        });
    }
}

/// How far two rectangles run into each other, the shorter way.
fn depth(a: Rect, b: Rect) -> u32 {
    let across = a.right().min(b.right()) - a.x.max(b.x);
    let down = a.bottom().min(b.bottom()) - a.y.max(b.y);
    u32::try_from(super::pixel(across.min(down))).unwrap_or(0)
}

/// Which way to move `b` to get it off `a`.
fn way_off(a: Rect, b: Rect) -> &'static str {
    let ((ax, ay), (bx, by)) = (a.centre(), b.centre());
    if (bx - ax).abs() / a.width.max(1.0) >= (by - ay).abs() / a.height.max(1.0) {
        if bx >= ax { "right_of" } else { "left_of" }
    } else if by >= ay {
        "below"
    } else {
        "above"
    }
}

/// Things that lie on each other. A frame round things, or a thing drawn inside a container, is
/// meant.
fn overlaps(found: &mut Found<'_>) {
    let things = found.things;
    let solid: Vec<&Thing> = things.iter().filter(|thing| thing.kind.solid()).collect();
    for (i, &a) in solid.iter().enumerate() {
        for &b in solid.iter().skip(i.saturating_add(1)) {
            if !(a.mine || b.mine) || a.rect.grown(-SLACK).shared(b.rect.grown(-SLACK)) <= 0.0 {
                continue;
            }
            // Inside one of the agent's only what it put there; round anything, a frame of theirs.
            let meant = |outer: &Thing, inner: &Thing| {
                outer.rect.contains(inner.rect)
                    && if outer.mine {
                        inner.inside.contains(&outer.id)
                    } else {
                        outer.hollow
                    }
            };
            if meant(a, b) || meant(b, a) {
                continue;
            }
            // The one drawn later lies on top; the agent can only move its own.
            let (top, under) = if b.mine { (b, a) } else { (a, b) };
            let fix = format!(
                "move \"{}\" {} \"{}\"",
                top.name,
                way_off(under.rect, top.rect),
                under.name
            );
            let what = format!(
                "{} is on top of {}, by {}",
                called(b),
                called(a),
                depth(a.rect, b.rect)
            );
            found.add("overlap", Severity::High, &[top, under], what, fix);
        }
    }
    let strokes: Vec<Vec<Point>> = things
        .iter()
        .filter(|thing| thing.kind == ThingKind::Drawing)
        .map(|thing| thing.path.clone())
        .collect();
    for drawing in gesture::read(&strokes) {
        if drawing.meaning != Meaning::Drawing {
            continue;
        }
        for &thing in &solid {
            if thing.mine
                && !drawing.rect.contains(thing.rect)
                && drawing.rect.shared(thing.rect) > 400.0
            {
                let what = format!("a drawing of theirs is over {}", called(thing));
                let fix = format!("ask them what it means, or move \"{}\"", thing.name);
                found.add("covered", Severity::Medium, &[thing], what, fix);
            }
        }
    }
}

/// Words that don't fit their shape, are missing, or lie on something else.
fn words(found: &mut Found<'_>) {
    let things = found.things;
    for thing in things
        .iter()
        .filter(|t| t.mine && t.kind != ThingKind::Text)
    {
        let Some(text) = &thing.text else { continue };
        let again = format!("erase \"{}\" and draw it with fewer words", thing.name);
        let Some(label) = thing.label else {
            let what = format!(
                "the words {} are missing from {}",
                quoted(text),
                called(thing)
            );
            found.add("words", Severity::High, &[thing], what, again);
            continue;
        };
        let room = match thing.kind {
            ThingKind::Circle => 0.75,
            ThingKind::Diamond => 0.55,
            _ => 1.0,
        };
        let too_big = !thing.kind.joins()
            && (label.rect.width > thing.rect.width.mul_add(room, SLACK)
                || label.rect.height > thing.rect.height + SLACK);
        if label.size < SMALLEST_WORDS || too_big {
            let what = format!("the words in {} don't fit it", called(thing));
            found.add("words", Severity::Medium, &[thing], what, again);
        }
        if thing.kind.joins() {
            for other in things.iter().filter(|t| t.kind.solid() && !t.titled) {
                if other.rect.grown(-SLACK).shared(label.rect) > 60.0 {
                    let what = format!("the words on {} lie on {}", called(thing), called(other));
                    let fix = format!("move \"{}\" further from the other end", other.name);
                    found.add("words", Severity::Low, &[thing, other], what, fix);
                }
            }
        }
    }
}

/// Arrows of the agent's with an end tied to nothing, or a way through a shape.
fn arrows(found: &mut Found<'_>) {
    let things = found.things;
    let known = |id: &String| things.iter().find(|thing| thing.id == *id);
    for arrow in things.iter().filter(|t| t.mine && t.kind.joins()) {
        let ends: Vec<Option<&Thing>> = arrow
            .ends
            .iter()
            .map(|id| id.as_ref().and_then(known))
            .collect();
        let again = format!("erase \"{}\" and draw it again", arrow.name);
        // A diagram's own lines, such as a timeline's, are meant to join nothing.
        let own_line = arrow.diagram.is_some() && arrow.ends.iter().all(Option::is_none);
        if ends.iter().any(Option::is_none) && !own_line {
            let what = format!("{} has a loose end", called(arrow));
            found.add("loose_end", Severity::High, &[arrow], what, again.clone());
        }
        // An area may be crossed: it is the parts in it that must not be.
        for thing in things
            .iter()
            .filter(|t| t.kind.solid() && !(t.titled && t.diagram.is_some()))
        {
            if arrow.inside.contains(&thing.id) {
                continue;
            }
            let an_end = ends.iter().flatten().any(|end| {
                end.id == thing.id
                    || end.inside.contains(&thing.id)
                    || (!thing.mine && thing.rect.contains(end.rect))
            });
            if !an_end && thing.rect.grown(-SLACK * 2.0).crossed(&arrow.path) {
                let what = format!("{} runs through {}", called(arrow), called(thing));
                let fix = if thing.mine {
                    format!("move \"{}\" out of its way", thing.name)
                } else {
                    again.clone()
                };
                found.add("through", Severity::Medium, &[arrow, thing], what, fix);
            }
        }
    }
}

/// Arrows of the agent's that run too close to another line, a thing or an area, or whose words
/// are too near one. What a plan's own parts do to each other is the layout's to keep, and is
/// not told here.
fn crowds(found: &mut Found<'_>) {
    let things = found.things;
    for crowded in crowded_by_agent(things) {
        let [first, second] = &crowded.ids;
        let (Some(a), Some(b)) = (
            things.iter().find(|t| t.id == *first),
            things.iter().find(|t| t.id == *second),
        ) else {
            continue;
        };
        if a.diagram.is_some() && a.diagram == b.diagram {
            continue;
        }
        let severity = if crowded.kind == crowd::Close::Words {
            Severity::Low
        } else {
            Severity::Medium
        };
        found.add(
            crowd::rule(crowded.kind),
            severity,
            &[a, b],
            crowd::describe(&crowded, things),
            crowd::mend(&crowded),
        );
    }
}

/// The arrows among `things` that cross one another, by name: those that join things, not the
/// lines a diagram is made of. With `only`, the pairs one of them is in.
pub(crate) fn crossings(things: &[Thing], only: &[String]) -> Vec<(String, String)> {
    let joining: Vec<&Thing> = things
        .iter()
        .filter(|t| t.mine && t.kind.joins() && t.ends.iter().all(Option::is_some))
        .collect();
    let parts = |t: &Thing| -> Vec<(Point, Point)> {
        t.path
            .windows(2)
            .filter_map(|w| match w {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
            .collect()
    };
    let mut found = Vec::new();
    for (i, a) in joining.iter().enumerate() {
        for b in joining.iter().skip(i.saturating_add(1)) {
            let asked = only.is_empty() || only.contains(&a.id) || only.contains(&b.id);
            // Arrows that share an end meet there.
            if !asked || a.ends.iter().any(|end| b.ends.contains(end)) {
                continue;
            }
            let other = parts(b);
            if parts(a)
                .iter()
                .any(|&p| other.iter().any(|&q| super::cross(p, q)))
            {
                found.push((a.name.clone(), b.name.clone()));
            }
        }
    }
    found
}

/// What the person can't see.
fn unseen(found: &mut Found<'_>, view: Rect) {
    let things = found.things;
    // A large diagram is bigger than a screen, which is no fault of any part of it.
    for thing in things.iter().filter(|t| t.mine && t.diagram.is_none()) {
        let whole = thing.rect.grown(1.0);
        if view.shared(whole) < whole.width * whole.height * 0.5 {
            let what = format!("{} is out of their view", called(thing));
            let fix = "leave it, or move it nearer the rest".to_owned();
            found.add("out_of_view", Severity::Low, &[thing], what, fix);
        }
    }
}

/// Everything wrong with these things, the worst first. `absent` is what was asked for and isn't
/// there, each with why, and `view` what the person can see.
pub(crate) fn check(
    things: &[Thing],
    view: Option<Rect>,
    absent: &[(String, String)],
) -> Vec<Fault> {
    checked(things, view, absent, true)
}

/// As `check`, less the lines that run too close: those are told by `own`, with their lengths.
pub(super) fn plain(things: &[Thing]) -> Vec<Fault> {
    checked(things, None, &[], false)
}

fn checked(
    things: &[Thing],
    view: Option<Rect>,
    absent: &[(String, String)],
    close: bool,
) -> Vec<Fault> {
    let mut found = Found {
        things,
        all: everything(things),
        faults: Vec::new(),
    };
    for (name, why) in absent {
        found.faults.push(Fault {
            problem: Problem {
                rule: "missing",
                severity: Severity::High,
                names: vec![name.clone()],
                at: "middle",
                what: format!("{} is not there: {why}", quoted(name)),
                fix: format!("draw \"{name}\" again if it still belongs"),
            },
            ids: Vec::new(),
        });
    }
    overlaps(&mut found);
    words(&mut found);
    arrows(&mut found);
    if close {
        crowds(&mut found);
    }
    if let Some(view) = view {
        unseen(&mut found, view);
    }
    let mut faults = found.faults;
    faults.dedup();
    faults.sort_by_key(|fault| fault.problem.severity);
    faults
}
