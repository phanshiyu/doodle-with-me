//! Changing a graph that already has places: what is there stays, and what is new goes in the
//! nearest free room beside what it joins.

use crate::scene::{CELL, Cell, Rect};

use super::geometry::count;
use super::graph::{End, HEADING, Input, PADDING, Placed};
use super::snap;

/// The least room between a new part and the others.
const CLEAR: f64 = 28.0;
/// How far from the wanted place the search goes, in rings.
const RINGS: i32 = 16;
/// After this many places where only the area's growth was in the way, any free place in the
/// open does: a crowded board must not keep the call waiting.
const MOST_TRIES: usize = 300;

/// Where each part and each empty area already is, when it is anywhere.
#[derive(Debug, Default)]
pub(super) struct Kept {
    pub(super) parts: Vec<Option<Rect>>,
    pub(super) frames: Vec<Option<Rect>>,
    /// The person's own things, which nothing goes on.
    pub(super) theirs: Vec<Rect>,
}

/// Whether area `inner` is `outer` or somewhere inside it.
fn within(input: &Input, inner: Option<usize>, outer: usize) -> bool {
    inner.is_some_and(|a| input.chain(End::Area(a)).contains(&End::Area(outer)))
}

/// How far the number of a stack reaches above it, and past its right side.
pub(super) const COUNT: (f64, f64) = (20.0, 36.0);

/// A stack with the room its number takes.
pub(super) fn with_count(part: Rect) -> Rect {
    let (beside, above) = COUNT;
    Rect::new(
        part.x,
        part.y - above,
        part.width + beside,
        part.height + above,
    )
}

/// An area round what it holds, no narrower than its name.
pub(super) fn around(held: Rect, title: f64) -> Rect {
    let width = 2.0_f64
        .mul_add(PADDING, held.width)
        .max(2.0_f64.mul_add(PADDING, title));
    Rect::new(
        (held.x + held.width / 2.0 - width / 2.0).round(),
        held.y - HEADING,
        width,
        held.height + HEADING + PADDING,
    )
}

/// The room every area takes round what is placed in it, the innermost first. An area with nothing
/// in it keeps the place it had.
pub(super) fn frames(
    input: &Input,
    parts: &[Option<Rect>],
    empty: &[Option<Rect>],
) -> Vec<Option<Rect>> {
    let depth = |a: usize| input.chain(End::Area(a)).len();
    let mut order: Vec<usize> = (0..input.frames.len()).collect();
    order.sort_by_key(|&a| std::cmp::Reverse(depth(a)));
    let mut found: Vec<Option<Rect>> = vec![None; input.frames.len()];
    for a in order {
        let own = input
            .parts
            .iter()
            .zip(parts)
            .filter(|(p, _)| p.area == Some(a))
            .filter_map(|(p, r)| r.map(|r| if p.counted { with_count(r) } else { r }));
        let nested = input
            .frames
            .iter()
            .zip(&found)
            .filter(|(f, _)| f.parent == Some(a))
            .filter_map(|(_, r)| *r);
        let held = own.chain(nested).reduce(Rect::union);
        let title = input.frames.get(a).map_or(0.0, |f| f.title);
        let rect = held.map_or_else(
            || empty.get(a).copied().flatten(),
            |held| Some(around(held, title)),
        );
        if let Some(slot) = found.get_mut(a) {
            *slot = rect;
        }
    }
    found
}

struct Board<'a> {
    input: &'a Input,
    parts: Vec<Option<Rect>>,
    empty: Vec<Option<Rect>>,
    theirs: &'a [Rect],
}

impl Board<'_> {
    /// Whether nothing lies where `spot` is.
    fn clear(&self, spot: Rect) -> bool {
        let room = spot.grown(CLEAR - 1.0);
        !self
            .parts
            .iter()
            .flatten()
            .chain(self.theirs)
            .any(|o| room.touches(*o, 0.0))
    }

    /// Whether a part of `area` could go at `spot` without lying on anything, and without its area
    /// growing over what is not in it.
    fn free(&self, spot: Rect, area: Option<usize>, now: &[Option<Rect>]) -> bool {
        let room = spot.grown(CLEAR - 1.0);
        if !self.clear(spot) {
            return false;
        }
        let on_frame = now.iter().enumerate().any(|(a, rect)| {
            rect.is_some_and(|rect| !within(self.input, area, a) && room.touches(rect, 0.0))
        });
        if on_frame {
            return false;
        }
        let Some(area) = area else {
            return true;
        };
        // With the part in it, each area round it is larger.
        let mut parts = self.parts.clone();
        parts.push(Some(spot));
        let mut input_parts = self.input.parts.clone();
        input_parts.push(super::graph::Part {
            width: spot.width,
            height: spot.height,
            area: Some(area),
            still: false,
            counted: false,
        });
        let with = Input {
            most: self.input.most,
            countable: self.input.countable,
            across: self.input.across,
            backwards: self.input.backwards,
            parts: input_parts,
            frames: self.input.frames.clone(),
            links: Vec::new(),
        };
        let grown = frames(&with, &parts, &self.empty);
        self.input.chain(End::Area(area)).iter().all(|end| {
            let End::Area(a) = *end else { return true };
            let (Some(Some(new)), old) = (grown.get(a), now.get(a).copied().flatten()) else {
                return true;
            };
            if old.is_some_and(|old| old.contains(*new)) {
                return true;
            }
            // What it did not already cover and now would.
            let fresh =
                |o: Rect| new.touches(o, 8.0) && !old.is_some_and(|old| old.touches(o, 8.0));
            let strangers = self
                .input
                .parts
                .iter()
                .zip(&self.parts)
                .filter(|(p, _)| !within(self.input, p.area, a))
                .filter_map(|(_, r)| *r);
            let others = now.iter().enumerate().filter_map(|(b, rect)| {
                let apart = !within(self.input, Some(b), a) && !within(self.input, Some(a), b);
                rect.filter(|_| apart)
            });
            !strangers
                .chain(others)
                .chain(self.theirs.iter().copied())
                .any(fresh)
        })
    }

    /// The free place nearest to `wanted`.
    fn near(&self, wanted: Rect, area: Option<usize>) -> Rect {
        // Places are tried cell by cell, the part in the middle of its cell or block of them.
        let spans = (
            snap::cells_for(wanted.width, CELL.0, snap::ACROSS),
            snap::cells_for(wanted.height, CELL.1, snap::DOWN),
        );
        let (cx, cy) = wanted.centre();
        let home = Cell::of((
            (spans.0 - 1.0).mul_add(-CELL.0 / 2.0, cx),
            (spans.1 - 1.0).mul_add(-CELL.1 / 2.0, cy),
        ))
        .rect();
        let base = (
            (spans.0.mul_add(CELL.0, -wanted.width) / 2.0 + home.x).round(),
            (spans.1.mul_add(CELL.1, -wanted.height) / 2.0 + home.y).round(),
        );
        let mut offsets: Vec<(i32, i32)> = (-RINGS..=RINGS)
            .flat_map(|x| (-RINGS..=RINGS).map(move |y| (x, y)))
            .collect();
        let far = |&(x, y): &(i32, i32)| (f64::from(x) * CELL.0).hypot(f64::from(y) * CELL.1);
        offsets.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let now = frames(self.input, &self.parts, &self.empty);
        let mut tries = 0_usize;
        for (x, y) in offsets {
            let spot = Rect::new(
                f64::from(x).mul_add(CELL.0, base.0),
                f64::from(y).mul_add(CELL.1, base.1),
                wanted.width,
                wanted.height,
            );
            let area = area.filter(|_| tries < MOST_TRIES);
            tries = tries.saturating_add(usize::from(self.clear(spot)));
            if self.free(spot, area, &now) {
                return spot;
            }
        }
        // Under everything, which is always free.
        let all = self
            .parts
            .iter()
            .flatten()
            .chain(self.theirs)
            .copied()
            .reduce(Rect::union);
        all.map_or(wanted, |all| {
            Rect::new(all.x, all.bottom() + 90.0, wanted.width, wanted.height)
        })
    }

    /// Where an end of a link is now.
    fn at(&self, end: End) -> Option<Rect> {
        match end {
            End::Node(n) => self.parts.get(n).copied().flatten(),
            End::Area(a) => frames(self.input, &self.parts, &self.empty)
                .get(a)
                .copied()
                .flatten(),
        }
    }

    /// Where a new part would best go: a layer on from what leads to it, a layer back from what it
    /// leads to, beside what shares its area, or after everything.
    fn wanted(&self, n: usize, width: f64, height: f64) -> Rect {
        let across = self.input.across;
        let me = End::Node(n);
        let linked = |from_me: bool| -> Vec<Rect> {
            self.input
                .links
                .iter()
                .filter_map(|l| {
                    let (own, other) = if from_me {
                        (l.from, l.to)
                    } else {
                        (l.to, l.from)
                    };
                    (own == me).then(|| self.at(other)).flatten()
                })
                .collect()
        };
        let (before, after) = (linked(false), linked(true));
        let middle = |of: &[Rect]| {
            let n = count(of.len().max(1));
            (
                of.iter().map(|r| r.centre().0).sum::<f64>() / n,
                of.iter().map(|r| r.centre().1).sum::<f64>() / n,
            )
        };
        let gap = 80.0;
        let back = self.input.backwards;
        if !before.is_empty() || !after.is_empty() {
            let onward = !before.is_empty();
            let of = if onward { &before } else { &after };
            let (cx, cy) = middle(of);
            let all = of.iter().copied().reduce(Rect::union).unwrap_or_default();
            let ahead = onward != back;
            return if across {
                let x = if ahead {
                    all.right() + gap
                } else {
                    all.x - gap - width
                };
                Rect::new(x, cy - height / 2.0, width, height)
            } else {
                let y = if ahead {
                    all.bottom() + gap
                } else {
                    all.y - gap - height
                };
                Rect::new(cx - width / 2.0, y, width, height)
            };
        }
        let area = self.input.parts.get(n).and_then(|p| p.area);
        let mates = self
            .input
            .parts
            .iter()
            .zip(&self.parts)
            .filter(|(p, _)| p.area == area && area.is_some())
            .filter_map(|(_, r)| *r)
            .reduce(Rect::union)
            .or_else(|| self.parts.iter().flatten().copied().reduce(Rect::union));
        mates.map_or_else(
            || Rect::new(0.0, 0.0, width, height),
            |all| {
                if across {
                    Rect::new(all.x, all.bottom() + CLEAR + 10.0, width, height)
                } else {
                    Rect::new(all.right() + CLEAR + 20.0, all.y, width, height)
                }
            },
        )
    }

    /// The new part with the most neighbours already placed.
    fn next(&self) -> Option<usize> {
        (0..self.parts.len())
            .filter(|&n| self.parts.get(n) == Some(&None))
            .max_by_key(|&n| {
                let joined = self
                    .input
                    .links
                    .iter()
                    .filter(|l| {
                        (l.from == End::Node(n) && self.at(l.to).is_some())
                            || (l.to == End::Node(n) && self.at(l.from).is_some())
                    })
                    .count();
                (joined, std::cmp::Reverse(n))
            })
    }
}

/// Places what is new, leaving the rest where it is.
pub(super) fn arrange(input: &Input, kept: &Kept) -> Placed {
    let parts: Vec<Option<Rect>> = input
        .parts
        .iter()
        .enumerate()
        .map(|(n, part)| {
            kept.parts.get(n).copied().flatten().map(|old| {
                // One with room enough stays exactly as it is.
                if old.width >= part.width && old.height >= part.height {
                    return old;
                }
                // Larger words grow a thing about its middle.
                Rect::new(
                    (old.x + (old.width - part.width) / 2.0).round(),
                    (old.y + (old.height - part.height) / 2.0).round(),
                    part.width,
                    part.height,
                )
            })
        })
        .collect();
    let mut board = Board {
        input,
        parts,
        empty: kept.frames.clone(),
        theirs: &kept.theirs,
    };
    for _ in 0..input.parts.len() {
        let Some(n) = board.next() else { break };
        let Some(part) = input.parts.get(n) else {
            break;
        };
        let wanted = board.wanted(n, part.width, part.height);
        let spot = board.near(wanted, part.area);
        if let Some(slot) = board.parts.get_mut(n) {
            *slot = Some(spot);
        }
    }
    // Areas with nothing in them are placed like parts.
    for (a, frame) in input.frames.iter().enumerate() {
        let drawn = frames(input, &board.parts, &board.empty);
        if drawn.get(a).copied().flatten().is_some() {
            continue;
        }
        let size = (2.0_f64.mul_add(PADDING, frame.title), HEADING + 60.0);
        let all = board.parts.iter().flatten().copied().reduce(Rect::union);
        let wanted = all.map_or_else(
            || Rect::new(0.0, 0.0, size.0, size.1),
            |all| Rect::new(all.right() + 60.0, all.y, size.0, size.1),
        );
        let spot = board.near(wanted, frame.parent);
        if let Some(slot) = board.empty.get_mut(a) {
            *slot = Some(spot);
        }
    }
    let drawn = frames(input, &board.parts, &board.empty);
    Placed {
        parts: board
            .parts
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect(),
        frames: drawn.into_iter().map(Option::unwrap_or_default).collect(),
        rows: Vec::new(),
    }
}
