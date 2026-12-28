//! Puts a layout on the board's grid: every part in the middle of a cell of its own, or of a
//! block of them when it is larger. What was left of, or above, something stays so.

use crate::scene::{CELL, Rect};

use super::geometry::count;
use super::graph::{End, HEADING, Input, PADDING, Placed};
use super::keep;
use super::nodes::LINE_SHOWS;

/// The least room there is between parts in neighbouring cells, across and down, so this is what
/// a block of cells has to leave.
pub(super) const ACROSS: f64 = 60.0;
/// Down, a part may nearly fill its cell, so that things of everyday heights stay in one row and
/// the arrows along a row stay straight. Rows that need more room get an empty one between.
pub(super) const DOWN: f64 = 20.0;

/// The room counted round words beside their width.
const AIR: f64 = 16.0;

/// How many cells something this long takes, in one direction.
pub(super) fn cells_for(length: f64, cell: f64, least: f64) -> f64 {
    ((length + least) / cell).ceil().max(1.0)
}

/// One direction of the grid.
#[derive(Debug, Clone, Copy)]
struct Way {
    across: bool,
}

impl Way {
    const fn start(self, r: Rect) -> f64 {
        if self.across { r.x } else { r.y }
    }

    const fn length(self, r: Rect) -> f64 {
        if self.across { r.width } else { r.height }
    }

    const fn cell(self) -> f64 {
        if self.across { CELL.0 } else { CELL.1 }
    }

    const fn least(self) -> f64 {
        if self.across { ACROSS } else { DOWN }
    }

    /// The room the borders of areas need between two ends, when one is before the other.
    fn borders(self, input: &Input, before: usize, after: usize) -> f64 {
        let held = |n: usize| input.chain(End::Node(n));
        let (first, second) = (held(before), held(after));
        let only =
            |a: &[End], b: &[End]| count(a.iter().skip(1).filter(|end| !b.contains(end)).count());
        let top = if self.across { PADDING } else { HEADING };
        only(&first, &second).mul_add(PADDING, only(&second, &first) * top)
    }

    /// The room the words of a link between the two need.
    fn words(self, input: &Input, before: usize, after: usize) -> f64 {
        let words = input
            .links
            .iter()
            .filter(|l| {
                let ends = [l.from, l.to];
                ends.contains(&End::Node(before)) && ends.contains(&End::Node(after))
            })
            .map(|l| if self.across { l.words.0 } else { l.words.1 })
            .fold(0.0, f64::max);
        if words > 0.0 {
            // Along a row the line and the head have to show beside the words.
            words
                + if self.across && input.countable {
                    LINE_SHOWS - AIR
                } else {
                    0.0
                }
        } else {
            0.0
        }
    }

    /// Which cell each part starts at: after all that was wholly before it.
    fn places(self, input: &Input, parts: &[Rect]) -> Vec<(f64, f64)> {
        let mut order: Vec<usize> = (0..parts.len()).collect();
        let start = |n: usize| parts.get(n).map_or(0.0, |r| self.start(*r));
        order.sort_by(|&a, &b| start(a).total_cmp(&start(b)));
        let mut found = vec![(0.0_f64, 1.0_f64); parts.len()];
        for (i, &n) in order.iter().enumerate() {
            let Some(&part) = parts.get(n) else { continue };
            let spans = cells_for(self.length(part), self.cell(), self.least());
            let mut at = 0.0_f64;
            for &q in order.iter().take(i) {
                let (Some(&other), Some(&(first, wide))) = (parts.get(q), found.get(q)) else {
                    continue;
                };
                if self.start(other) + self.length(other) > self.start(part) + 0.5 {
                    continue;
                }
                // What is left free between the two when their cells touch.
                let room = |length: f64, spans: f64| (spans.mul_add(self.cell(), -length)) / 2.0;
                let free = room(self.length(other), wide) + room(self.length(part), spans);
                let need = self.borders(input, q, n).max(self.words(input, q, n));
                let skipped = ((need - free) / self.cell()).ceil().max(0.0);
                at = at.max(first + wide + skipped);
            }
            if let Some(slot) = found.get_mut(n) {
                *slot = (at, spans);
            }
        }
        found
    }
}

/// Moves every part into cells of its own, and draws the areas round them again. Cell corners are
/// at whole numbers of cells from zero.
pub(super) fn snap(input: &Input, placed: &mut Placed) {
    let across = Way { across: true }.places(input, &placed.parts);
    let down = Way { across: false }.places(input, &placed.parts);
    for ((rect, (column, wide)), (row, tall)) in placed.parts.iter_mut().zip(across).zip(down) {
        rect.x = column
            .mul_add(CELL.0, wide.mul_add(CELL.0, -rect.width) / 2.0)
            .round();
        rect.y = row
            .mul_add(CELL.1, tall.mul_add(CELL.1, -rect.height) / 2.0)
            .round();
    }
    // An area with nothing in it has no parts to follow: it goes after everything.
    let right = placed
        .parts
        .iter()
        .map(|r| Rect::right(*r))
        .fold(0.0, f64::max);
    let parts: Vec<Option<Rect>> = placed.parts.iter().copied().map(Some).collect();
    let empty: Vec<Option<Rect>> = placed
        .frames
        .iter()
        .enumerate()
        .map(|(a, r)| {
            Some(Rect::new(
                count(a).mul_add(CELL.0, right + ACROSS),
                0.0,
                r.width,
                r.height,
            ))
        })
        .collect();
    placed.frames = keep::frames(input, &parts, &empty)
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect();
}
