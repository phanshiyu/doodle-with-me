//! A long graph without areas, cut into rows that each read the way the plan does, like lines of
//! text; for a diagram that reads down, into columns side by side. What is in a row stays as the
//! layered layout had it.

use crate::scene::{CELL, Point, Rect};

use super::geometry::count;
use super::graph::{End, Input, Placed};
use super::route::{Face, GAP};
use super::snap::{ACROSS, DOWN, cells_for};

/// The most rows tried.
const MOST_ROWS: usize = 8;
/// The least free room between two rows, for the arrow that goes back to the start of the next.
const LANE: f64 = 96.0;
/// The room words on that arrow need beside what they take themselves.
const ROUND_WORDS: f64 = 60.0;
/// How much more free room each further arrow between two rows takes.
const EACH_MORE: f64 = 40.0;
/// How far the arrow to the next row goes past a row it has to get round.
const PAST: f64 = 24.0;
/// The least it keeps from a part it goes by.
const BY: f64 = 16.0;
/// The most empty cells put between two rows.
const MOST_EMPTY: usize = 4;

/// A part in cells: along the way the diagram reads, from where it starts reading, and across it.
#[derive(Debug, Clone, Copy)]
struct At {
    along: usize,
    long: usize,
    across: usize,
    wide: usize,
}

impl At {
    /// The cell after its last, along the way the diagram reads.
    const fn end(self) -> usize {
        self.along.saturating_add(self.long)
    }

    /// The cell after its last across it.
    const fn past(self) -> usize {
        self.across.saturating_add(self.wide)
    }
}

const fn cell(across: bool) -> (f64, f64) {
    if across {
        (CELL.0, CELL.1)
    } else {
        (CELL.1, CELL.0)
    }
}

/// The number of the cell that `at` is in, counted from zero.
fn number(at: f64, size: f64) -> usize {
    let cells = (at / size).floor().max(0.0);
    (0..4_096_usize)
        .find(|&n| count(n) >= cells)
        .unwrap_or(4_095)
}

fn spans(length: f64, size: f64, least: f64) -> usize {
    number(cells_for(length, size, least).mul_add(size, -1.0), size).saturating_add(1)
}

/// The parts of a layout on the grid, its corner at zero.
fn cells(input: &Input, parts: &[Rect]) -> Vec<At> {
    let (main, cross) = cell(input.across);
    let (least_main, least_cross) = if input.across {
        (ACROSS, DOWN)
    } else {
        (DOWN, ACROSS)
    };
    let mut found: Vec<At> = parts
        .iter()
        .map(|r| {
            let (x, long, y, wide) = if input.across {
                (r.x, r.width, r.y, r.height)
            } else {
                (r.y, r.height, r.x, r.width)
            };
            At {
                along: number(x, main),
                long: spans(long, main, least_main),
                across: number(y, cross),
                wide: spans(wide, cross, least_cross),
            }
        })
        .collect();
    if input.backwards {
        let end = found.iter().map(|a| At::end(*a)).max().unwrap_or(0);
        for at in &mut found {
            at.along = end.saturating_sub(at.end());
        }
    }
    found
}

/// Where rows of about `long` cells can be cut apart: between parts, never through one.
fn cuts(at: &[At], long: usize) -> Vec<usize> {
    let end = at.iter().map(|a| At::end(*a)).max().unwrap_or(0);
    let clear = |p: usize| !at.iter().any(|a| a.along < p && p < a.end());
    let mut found = Vec::new();
    let mut start = 0_usize;
    while end.saturating_sub(start) > long {
        let last = start.saturating_add(long);
        let next = (start.saturating_add(1)..=last)
            .rev()
            .find(|&p| clear(p))
            .or_else(|| (last.saturating_add(1)..end).find(|&p| clear(p)));
        let Some(next) = next else { break };
        found.push(next);
        start = next;
    }
    found
}

/// The free room needed between a row and the one before: for the words of the arrows that go
/// from one row to another, and for each arrow that passes there.
fn room_between(input: &Input, rows: &[usize], row: usize) -> f64 {
    let ends = |from: End, to: End| match (from, to) {
        (End::Node(a), End::Node(b)) => rows.get(a).copied().zip(rows.get(b).copied()),
        _ => None,
    };
    let words = input
        .links
        .iter()
        .filter(|l| ends(l.from, l.to).is_some_and(|(a, b)| a != b))
        .map(|l| if input.across { l.words.1 } else { l.words.0 })
        .fold(0.0, f64::max);
    let passing = input
        .links
        .iter()
        .filter(|l| ends(l.from, l.to).is_some_and(|(a, b)| a.min(b) < row && a.max(b) >= row))
        .count();
    count(passing.saturating_sub(1)).mul_add(EACH_MORE, LANE.max(words + ROUND_WORDS))
}

/// The layout with its rows one under the other, or its columns side by side.
fn folded(input: &Input, placed: &Placed, at: &[At], cuts: &[usize]) -> Placed {
    let (main, cross) = cell(input.across);
    let rows: Vec<usize> = at
        .iter()
        .map(|a| cuts.iter().filter(|&&c| c <= a.along).count())
        .collect();
    let of = |row: usize| {
        at.iter()
            .zip(&rows)
            .filter(move |(_, r)| **r == row)
            .map(|(a, _)| *a)
    };
    let first = |row: usize| of(row).map(|a| a.along).min().unwrap_or(0);
    let longest = (0..=cuts.len())
        .map(|row| {
            let end = of(row).map(At::end).max().unwrap_or(0);
            end.saturating_sub(first(row))
        })
        .max()
        .unwrap_or(0);
    let mut parts = placed.parts.clone();
    // Where the row before ends, in pixels across.
    let mut before: Option<(usize, f64)> = None;
    for row in 0..=cuts.len() {
        let top = of(row).map(|a| a.across).min().unwrap_or(0);
        let tall = of(row)
            .map(|a| a.past().saturating_sub(top))
            .max()
            .unwrap_or(0);
        // How far into its first cell the row's nearest part starts.
        let inset = of(row)
            .filter(|a| a.across == top)
            .zip(
                at.iter()
                    .zip(&rows)
                    .zip(&placed.parts)
                    .filter(|((a, r), _)| **r == row && a.across == top),
            )
            .map(|(_, ((a, _), rect))| {
                let low = if input.across { rect.y } else { rect.x };
                count(a.across).mul_add(-cross, low)
            })
            .fold(f64::MAX, f64::min);
        let need = room_between(input, &rows, row);
        let offset = before.map_or(0, |(next, end)| {
            let free = (0..MOST_EMPTY)
                .find(|&n| count(next.saturating_add(n)).mul_add(cross, inset) - end >= need)
                .unwrap_or(MOST_EMPTY);
            next.saturating_add(free)
        });
        let mut low_end = 0.0_f64;
        for ((rect, a), r) in parts.iter_mut().zip(at).zip(&rows) {
            if *r != row {
                continue;
            }
            let start = a.along.saturating_sub(first(row));
            let along = if input.backwards {
                longest.saturating_sub(start.saturating_add(a.long))
            } else {
                start
            };
            let down = offset.saturating_add(a.across.saturating_sub(top));
            let (length, wide) = if input.across {
                (rect.width, rect.height)
            } else {
                (rect.height, rect.width)
            };
            let x = count(along)
                .mul_add(main, count(a.long).mul_add(main, -length) / 2.0)
                .round();
            let y = count(down)
                .mul_add(cross, count(a.wide).mul_add(cross, -wide) / 2.0)
                .round();
            (rect.x, rect.y) = if input.across { (x, y) } else { (y, x) };
            low_end = low_end.max(y + wide);
        }
        before = Some((offset.saturating_add(tall), low_end));
    }
    Placed {
        parts,
        frames: placed.frames.clone(),
        rows,
    }
}

/// The ways of cutting a layout into rows that are worth comparing: two rows and more, of each
/// length that cuts it differently.
pub(super) fn ways(input: &Input, placed: &Placed) -> Vec<Placed> {
    let at = cells(input, &placed.parts);
    let end = at.iter().map(|a| At::end(*a)).max().unwrap_or(0);
    let mut tried: Vec<Vec<usize>> = Vec::new();
    for long in (2..end).rev() {
        let found = cuts(&at, long);
        if !found.is_empty() && found.len() < MOST_ROWS && !tried.contains(&found) {
            tried.push(found);
        }
    }
    tried
        .iter()
        .map(|cuts| folded(input, placed, &at, cuts))
        .collect()
}

/// A part's room as it reads: along the way the diagram reads, then across it.
fn read(input: &Input, r: Rect) -> Rect {
    let r = if input.across {
        r
    } else {
        Rect::new(r.y, r.x, r.height, r.width)
    };
    if input.backwards {
        Rect::new(-r.right(), r.y, r.width, r.height)
    } else {
        r
    }
}

/// The way of the arrow from a part in one row to a part in the next: out of it towards the next
/// row, or round the end of its own where something is in the way, back along the free room
/// between the two, and into the other the same way. `shared` where other arrows pass there too.
/// `None` when the two aren't a row apart or no such way is clear.
pub(super) fn wrap_way(
    input: &Input,
    placed: &Placed,
    (from, to): (usize, usize),
    shared: bool,
) -> Option<Vec<Point>> {
    let (&above, &below) = (placed.rows.get(from)?, placed.rows.get(to)?);
    if below != above.checked_add(1)? {
        return None;
    }
    let parts: Vec<Rect> = placed.parts.iter().map(|r| read(input, *r)).collect();
    let (a, b) = (*parts.get(from)?, *parts.get(to)?);
    let of = |row: usize| {
        parts
            .iter()
            .zip(&placed.rows)
            .filter(move |(_, r)| **r == row)
            .map(|(p, _)| *p)
    };
    let low = of(above).map(Rect::bottom).fold(f64::MIN, f64::max);
    let high = of(below).map(|r| r.y).fold(f64::MAX, f64::min);
    let lane = f64::midpoint(low, high);
    // Where other arrows use the middle of these sides, a little to one side of it.
    let aside = |r: Rect, by: f64| {
        let off = if shared {
            (r.width / 4.0).min(30.0)
        } else {
            0.0
        };
        off.mul_add(by, r.centre().0)
    };
    let clear = |path: &[Point]| {
        !parts.iter().enumerate().any(|(n, r)| {
            let room = if n == from || n == to { -1.0 } else { BY };
            r.grown(room).crossed(path)
        })
    };
    let straight = {
        let x = aside(a, 1.0);
        vec![(x, a.bottom() + GAP), (x, lane)]
    };
    let out = of(above).map(Rect::right).fold(f64::MIN, f64::max) + PAST;
    let round = vec![
        (a.right() + GAP, a.centre().1),
        (out, a.centre().1),
        (out, lane),
    ];
    let under = {
        let x = aside(b, -1.0);
        vec![(x, lane), (x, b.y - GAP)]
    };
    let back = of(below).map(|r| r.x).fold(f64::MAX, f64::min) - PAST;
    let into = vec![
        (back, lane),
        (back, b.centre().1),
        (b.x - GAP, b.centre().1),
    ];
    let found = [&straight, &round].into_iter().find_map(|first| {
        [&under, &into].into_iter().find_map(|last| {
            let path: Vec<Point> = first.iter().chain(last).copied().collect();
            clear(&path).then_some(path)
        })
    })?;
    Some(
        found
            .into_iter()
            .map(|(u, v)| {
                let u = if input.backwards { -u } else { u };
                if input.across { (u, v) } else { (v, u) }
            })
            .collect(),
    )
}

/// The sides an arrow from one row to another leaves and enters by: those that face the free
/// room between the rows. `None` when the two don't stand one row past the other.
pub(super) fn faces(a: Rect, b: Rect, across: bool) -> Option<(Face, Face)> {
    let (first, last) = if across {
        ((a.y, a.bottom()), (b.y, b.bottom()))
    } else {
        ((a.x, a.right()), (b.x, b.right()))
    };
    let onward = if last.0 >= first.1 + 40.0 {
        true
    } else if first.0 >= last.1 + 40.0 {
        false
    } else {
        return None;
    };
    Some(match (across, onward) {
        (true, true) => (Face::Bottom, Face::Top),
        (true, false) => (Face::Top, Face::Bottom),
        (false, true) => (Face::Right, Face::Left),
        (false, false) => (Face::Left, Face::Right),
    })
}

/// The row of each part, where only some have one already: a new one is of the row it stands
/// nearest to.
pub(super) fn rows_of(input: &Input, parts: &[Rect], known: &[Option<usize>]) -> Vec<usize> {
    let across = |r: &Rect| {
        if input.across {
            r.centre().1
        } else {
            r.centre().0
        }
    };
    parts
        .iter()
        .zip(known)
        .map(|(part, row)| {
            row.unwrap_or_else(|| {
                parts
                    .iter()
                    .zip(known)
                    .filter_map(|(other, row)| {
                        Some(((across(other) - across(part)).abs(), (*row)?))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map_or(0, |found| found.1)
            })
        })
        .collect()
}
