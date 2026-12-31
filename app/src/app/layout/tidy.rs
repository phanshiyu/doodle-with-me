//! Takes the needless steps out of the arrows of a finished layout: a straight line where the two
//! ends face each other, and no little jog where there is another way. An arrow is only changed
//! if it keeps the promises at least as well afterwards.

use crate::domain::page::{Form, Kind};
use crate::scene::{Point, Rect, path_of};

use super::geometry::{FONT, room};
use super::nodes::{Was, labelled, lines_of};
use super::piece::{self, Piece};
use super::promises::{self, HEAD_ROOM};

/// Where an arrow stops short of the shape it joins.
const GAP: f64 = 6.0;
/// How near the corner of a shape a straight arrow may leave or arrive.
const CORNER_ROOM: f64 = 8.0;
/// How far a stretch is tried to either side.
const NUDGES: [f64; 5] = [8.0, 16.0, 24.0, 32.0, 48.0];
/// An arrow with more faults than this is not mended by moving one stretch.
const SMALL: usize = 2;

/// One end of an arrow: its room, and how far in from its corners an arrow has to stay.
#[derive(Clone, Copy)]
struct End {
    rect: Rect,
    rounded: bool,
}

impl End {
    fn of(piece: &Piece) -> Self {
        let mark = &piece.mark;
        Self {
            rect: piece.rect(),
            rounded: matches!(mark.kind, Kind::Circle | Kind::Diamond)
                || matches!(
                    mark.form,
                    Some(Form::Cloud | Form::Person | Form::Start | Form::End)
                ),
        }
    }

    /// The stretch of a side an arrow may use: across the top and bottom, or down the sides.
    fn span(self, across: bool) -> (f64, f64) {
        let r = self.rect;
        let (from, long) = if across {
            (r.x, r.width)
        } else {
            (r.y, r.height)
        };
        let off = if self.rounded {
            long / 2.0 - promises::oval_reach(r, across)
        } else {
            CORNER_ROOM
        };
        (from + off, from + long - off)
    }
}

/// The straight ways from one end to the other, where they face each other: at the height the
/// arrow left, the height it arrived, or in the middle of what the two share.
fn straight(from: End, to: End, path: &[Point]) -> Vec<Vec<Point>> {
    let mut found = Vec::new();
    let (a, b) = (from.rect, to.rect);
    let (Some(&first), Some(&last)) = (path.first(), path.last()) else {
        return found;
    };
    // `across`: the line runs up or down, and its place is measured across.
    for across in [false, true] {
        let (one, other) = (from.span(across), to.span(across));
        let (low, high) = (one.0.max(other.0), one.1.min(other.1));
        let (start, end, before) = if across {
            (a.y, b.y, a.bottom() < b.y)
        } else {
            (a.x, b.x, a.right() < b.x)
        };
        let after = if across {
            b.bottom() < start
        } else {
            b.right() < start
        };
        if low > high || !(before || after) {
            continue;
        }
        let near = |r: Rect, onward: bool| match (across, onward) {
            (false, true) => r.right() + GAP,
            (false, false) => r.x - GAP,
            (true, true) => r.bottom() + GAP,
            (true, false) => r.y - GAP,
        };
        let (leave, arrive) = (near(a, end > start), near(b, end < start));
        let along = |p: Point| if across { p.0 } else { p.1 };
        for at in [along(first), along(last), f64::midpoint(low, high)] {
            let at = at.clamp(low, high);
            found.push(if across {
                vec![(at, leave), (at, arrive)]
            } else {
                vec![(leave, at), (arrive, at)]
            });
        }
    }
    found
}

/// The ways with one short step taken out, by moving what comes before it or after it into line.
fn unjogged(from: End, to: End, turns: &[Point]) -> Vec<Vec<Point>> {
    let mut found = Vec::new();
    for (i, four) in turns.windows(4).enumerate() {
        // A stretch, the step, and the stretch after it.
        let &[first, near, far, last] = four else {
            continue;
        };
        let jog = (far.0 - near.0).hypot(far.1 - near.1);
        let square = (level(first, near) && upright(near, far) && level(far, last))
            || (upright(first, near) && level(near, far) && upright(far, last));
        if jog >= HEAD_ROOM || !square {
            continue;
        }
        let step = (far.0 - near.0, far.1 - near.1);
        // What comes before the step moved on to the line after it, then the other way about.
        found.extend(shifted(from, to, turns, [i, i.saturating_add(1)], step));
        let back = (-step.0, -step.1);
        let after = [i.saturating_add(2), i.saturating_add(3)];
        found.extend(shifted(from, to, turns, after, back));
    }
    found
}

/// The way with two of its points moved, if an end that moved is still on the side of its shape.
fn shifted(
    from: End,
    to: End,
    turns: &[Point],
    moved: [usize; 2],
    by: Point,
) -> Option<Vec<Point>> {
    let mut way = turns.to_vec();
    for k in moved {
        if let Some(p) = way.get_mut(k) {
            *p = (p.0 + by.0, p.1 + by.1);
        }
    }
    let held = |k: usize, end: End, next: usize| {
        let (Some(&p), Some(&q)) = (way.get(k), way.get(next)) else {
            return false;
        };
        let across = upright(p, q);
        let (low, high) = end.span(across);
        let at = if across { p.0 } else { p.1 };
        !moved.contains(&k) || (low..=high).contains(&at)
    };
    let last = way.len().saturating_sub(1);
    (held(0, from, 1) && held(last, to, last.saturating_sub(1))).then(|| promises::turns_of(&way))
}

/// The ways with one stretch a little further to either side, for an arrow at fault: off the
/// edge of an area, or out of another's way.
fn nudged(from: End, to: End, turns: &[Point]) -> Vec<Vec<Point>> {
    let mut found = Vec::new();
    for (i, pair) in turns.windows(2).enumerate() {
        let &[a, b] = pair else { continue };
        let (across, down) = (level(a, b), upright(a, b));
        if across == down {
            continue;
        }
        for far in NUDGES.into_iter().flat_map(|far| [far, -far]) {
            let by = if down { (far, 0.0) } else { (0.0, far) };
            found.extend(shifted(from, to, turns, [i, i.saturating_add(1)], by));
        }
    }
    found
}

/// The ways with a first or last stretch too short for a head made long enough, by moving the
/// stretch before it further from the shape.
fn headed(from: End, to: End, turns: &[Point]) -> Vec<Vec<Point>> {
    let count = turns.len();
    let at = |i: usize| turns.get(i).copied().unwrap_or_default();
    // The end, the point next to it, and the two to move.
    let ends = [
        (0, 1, [1, 2]),
        (
            count.saturating_sub(1),
            count.saturating_sub(2),
            [count.saturating_sub(3), count.saturating_sub(2)],
        ),
    ];
    ends.into_iter()
        .filter_map(|(end, next, moved)| {
            let (a, b) = (at(end), at(next));
            let long = (b.0 - a.0).hypot(b.1 - a.1);
            if count < 3 || long >= HEAD_ROOM || long < 1.0 {
                return None;
            }
            let more = (HEAD_ROOM - long) / long;
            let by = ((b.0 - a.0) * more, (b.1 - a.1) * more);
            shifted(from, to, turns, moved, by)
        })
        .collect()
}

fn level(a: Point, b: Point) -> bool {
    (a.1 - b.1).abs() < 0.5
}

fn upright(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < 0.5
}

/// The same arrow along another way, with its words put on a clear part of it.
fn along(arrow: &Piece, way: &[Point], solid: &[Rect]) -> Piece {
    let mut new = arrow.clone();
    let way = if arrow.mark.label.is_empty() {
        way.to_vec()
    } else {
        let (width, height) = room(&arrow.mark.label, FONT);
        labelled(way, (width + 16.0, height + 8.0), solid, &[], &[]).0
    };
    let drawn = piece::path(arrow.mark.kind, &way, arrow.mark.colour);
    new.mark.x = drawn.x;
    new.mark.y = drawn.y;
    new.mark.width = drawn.width;
    new.mark.height = drawn.height;
    new.mark.points = drawn.points;
    new
}

/// Straightens what can be straightened among `pieces`, one arrow at a time. Nothing is done
/// to a board whose parts are where the person or an earlier showing left them.
pub(super) fn straighten(pieces: &mut [Piece], countable: bool, was: &Was) {
    if !was.pins.is_empty() {
        return;
    }
    // What words must not lie on: the parts, and the edges and names of areas.
    let mut solid: Vec<Rect> = pieces
        .iter()
        .filter(|p| p.ends.is_none() && !p.framing && !super::is_area(&p.key))
        .map(Piece::rect)
        .chain(was.theirs.iter().copied())
        .collect();
    for area in pieces.iter().filter(|p| super::is_area(&p.key)) {
        solid.extend(lines_of(area.rect(), room(&area.mark.label, FONT).0));
    }
    for i in 0..pieces.len() {
        // Each step taken out may leave another to take.
        for _ in 0..3 {
            let Some(arrow) = pieces.get(i) else { break };
            let Some([from, to]) = arrow.ends.as_ref().filter(|[from, to]| from != to) else {
                break;
            };
            let end = |key: &str| pieces.iter().find(|p| p.key == key).map(End::of);
            let (Some(from), Some(to)) = (end(from), end(to)) else {
                break;
            };
            let path = path_of(&arrow.mark);
            let turns = promises::turns_of(&path);
            let (arrow, key) = (arrow.clone(), arrow.key.clone());
            let before = promises::broken_with(pieces, countable, &key);
            let tight = promises::tight_with(pieces, countable, &key);
            if turns.len() <= 2 && before.count() == 0 && tight == 0 {
                break;
            }
            let mut candidates = straight(from, to, &path);
            candidates.extend(unjogged(from, to, &turns));
            candidates.extend(headed(from, to, &turns));
            if (1..=SMALL).contains(&before.count()) || tight > 0 {
                candidates.extend(nudged(from, to, &turns));
            }
            let found = best(
                pieces,
                countable,
                i,
                candidates,
                (&arrow, &solid),
                (before, tight),
            );
            let Some(new) = found else { break };
            if let Some(slot) = pieces.get_mut(i) {
                *slot = new;
            }
        }
    }
}

/// The best of the ways tried for the arrow at `i`: the one with the fewest faults, then the
/// fewest turns. A change has to take something away, a fault or a turn.
fn best(
    pieces: &mut [Piece],
    countable: bool,
    i: usize,
    candidates: Vec<Vec<Point>>,
    (arrow, solid): (&Piece, &[Rect]),
    (before, tight): (promises::Faults, usize),
) -> Option<Piece> {
    let turns = |p: &Piece| promises::turns_of(&path_of(&p.mark)).len();
    let mut best: Option<(promises::Faults, usize, usize, Piece)> = None;
    for way in candidates {
        let new = along(arrow, &way, solid);
        let bends = turns(&new);
        if let Some(slot) = pieces.get_mut(i) {
            slot.clone_from(&new);
        }
        let now = promises::broken_with(pieces, countable, &arrow.key);
        let closer = promises::tight_with(pieces, countable, &arrow.key);
        let gains = now < before
            || (now == before && (closer < tight || (closer == tight && bends < turns(arrow))));
        if gains
            && best
                .as_ref()
                .is_none_or(|b| (now, closer, bends) < (b.0, b.1, b.2))
        {
            best = Some((now, closer, bends, new));
            if now.count() == 0 && closer == 0 && bends <= 2 {
                break;
            }
        }
    }
    if let Some(slot) = pieces.get_mut(i) {
        slot.clone_from(arrow);
    }
    best.map(|(_, _, _, piece)| piece)
}
