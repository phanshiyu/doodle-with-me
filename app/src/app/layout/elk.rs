//! A new diagram as ELK set it out: the question for it, and its answer as places and ways.

use crate::domain::arrange::{Answer, Area, Link, Part, Question};
use crate::scene::{Point, Rect};

use super::graph::{End, HEADING, Input, PADDING, Placed};
use super::promises::{self, HEAD_ROOM};
use super::route::GAP;
use super::tracks::{self, Laid};

/// How far arrows stay from a part, and from one that may get a number at its corner.
const BY_A_PART: f64 = 32.0;
const BY_A_NUMBER: f64 = 52.0;

fn name(end: End) -> String {
    match end {
        End::Node(n) => format!("p{n}"),
        End::Area(a) => format!("a{a}"),
    }
}

pub(super) fn question(input: &Input) -> Question {
    Question {
        across: input.across,
        backwards: input.backwards,
        heading: HEADING,
        padding: PADDING,
        clear: if input.countable {
            BY_A_NUMBER
        } else {
            BY_A_PART
        },
        parts: input
            .parts
            .iter()
            .map(|part| Part {
                width: part.width,
                height: part.height,
                area: part.area,
                still: part.still,
            })
            .collect(),
        areas: input
            .frames
            .iter()
            .map(|area| Area {
                parent: area.parent,
                title: area.title,
                across: area.across,
            })
            .collect(),
        links: input
            .links
            .iter()
            .map(|link| {
                // An arrow against the work is set out the way the work goes.
                let (from, to) = if link.back {
                    (link.to, link.from)
                } else {
                    (link.from, link.to)
                };
                Link {
                    from: name(from),
                    to: name(to),
                    words: link.words,
                }
            })
            .collect(),
    }
}

const fn rect([x, y, width, height]: [f64; 4]) -> Rect {
    Rect::new(x.round(), y.round(), width.round(), height.round())
}

/// A point this far from `from` on the way to `to`.
fn towards(from: Point, to: Point, far: f64) -> Point {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let part = far / dx.hypot(dy).max(1.0);
    (dx.mul_add(part, from.0), dy.mul_add(part, from.1))
}

/// The end of a way at an area, moved straight on or back to where the area's edge now is.
fn to_the_edge(way: &mut [Point], was: Rect, now: Rect) {
    let [end, next, ..] = way else { return };
    if (end.1 - next.1).abs() < 0.5 {
        end.0 = if (end.0 - was.x).abs() < (end.0 - was.right()).abs() {
            now.x
        } else {
            now.right()
        };
        end.1 = end.1.clamp(now.y, now.bottom());
        next.1 = end.1;
    } else {
        end.1 = if (end.1 - was.y).abs() < (end.1 - was.bottom()).abs() {
            now.y
        } else {
            now.bottom()
        };
        end.0 = end.0.clamp(now.x, now.right());
        next.0 = end.0;
    }
}

/// Ways end at the edge of a thing; ours leave a little room there.
fn off_the_edges(way: &[Point]) -> Vec<Point> {
    let mut way = way.to_vec();
    let ends = (way.first().copied(), way.get(1).copied());
    if let (Some(first), Some(next)) = ends
        && let Some(slot) = way.first_mut()
    {
        *slot = towards(first, next, GAP);
    }
    way.reverse();
    way
}

/// The way with its words where ELK kept room for them: the page writes them in the middle of the
/// list of points.
fn with_words(way: &[Point], middle: Point) -> Vec<Point> {
    let mut best: Option<(f64, usize, Point, f64)> = None;
    for (i, pair) in way.windows(2).enumerate() {
        let &[a, b] = pair else { continue };
        let on = (
            middle.0.clamp(a.0.min(b.0), a.0.max(b.0)),
            middle.1.clamp(a.1.min(b.1), a.1.max(b.1)),
        );
        let off = (on.0 - middle.0).hypot(on.1 - middle.1);
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let before = (on.0 - a.0).hypot(on.1 - a.1);
        let mut half = before.min(long - before).min(long * 0.2);
        if i == 0 {
            half = half.min(before - HEAD_ROOM);
        }
        if i.saturating_add(2) == way.len() {
            half = half.min(long - before - HEAD_ROOM);
        }
        if best.is_none_or(|b| off < b.0) {
            best = Some((off, i, on, half.max(1.0)));
        }
    }
    best.map_or_else(
        || way.to_vec(),
        |(_, at, on, half)| promises::around(way, at, on, half),
    )
}

/// The answer as our own layout gives it, if it is one for this diagram. `round` draws the way of
/// the arrow with this number from a thing back to itself.
pub(super) fn read(
    input: &Input,
    answer: &Answer,
    round: impl Fn(usize, Rect) -> Vec<Point>,
) -> Option<(Placed, Vec<Laid>)> {
    let given = [answer.parts.len(), answer.areas.len()];
    let fits = given == [input.parts.len(), input.frames.len()]
        && [answer.ways.len(), answer.words.len()] == [input.links.len(); 2];
    let whole = answer
        .parts
        .iter()
        .chain(&answer.areas)
        .all(|r| r.iter().all(|n| n.is_finite() && n.abs() < 1e6))
        && answer
            .ways
            .iter()
            .flatten()
            .chain(answer.words.iter().flatten())
            .all(|p| p.0.is_finite() && p.1.is_finite());
    if !fits || !whole {
        return None;
    }
    let given: Vec<Rect> = answer.areas.iter().copied().map(rect).collect();
    let mut placed = Placed {
        parts: answer.parts.iter().copied().map(rect).collect(),
        frames: given.clone(),
        rows: Vec::new(),
    };
    // An area is drawn round its parts, without the room that arrows took inside it.
    tracks::frame_again(input, &mut placed);
    let laid = input
        .links
        .iter()
        .zip(answer.ways.iter().zip(&answer.words))
        .enumerate()
        .map(|(i, (link, (way, words)))| {
            let path = if link.from == link.to {
                let at = match link.from {
                    End::Node(n) => placed.parts.get(n),
                    End::Area(a) => placed.frames.get(a),
                };
                round(i, at.copied()?)
            } else if way.len() < 2 {
                return None;
            } else {
                let mut way: Vec<Point> = way.iter().map(|p| (p.0.round(), p.1.round())).collect();
                if link.back {
                    way.reverse();
                }
                for end in [link.from, link.to] {
                    if let End::Area(a) = end {
                        to_the_edge(&mut way, *given.get(a)?, *placed.frames.get(a)?);
                    }
                    way.reverse();
                }
                let way = off_the_edges(&off_the_edges(&way));
                match words {
                    Some(middle) => with_words(&way, *middle),
                    None => way,
                }
            };
            Some(Laid {
                path,
                narrow: false,
            })
        })
        .collect::<Option<Vec<Laid>>>()?;
    Some((placed, laid))
}
