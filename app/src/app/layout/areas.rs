//! Graphs with areas, laid out as a person would: each area is a block of cells, the blocks are
//! set in order along the way the diagram reads and close together, and then slid across it until
//! the things that arrows join stand level. Between two blocks that arrows with words pass between
//! there is an empty lane.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::scene::{CELL, Rect};

use super::geometry::count;
use super::graph::{End, HEADING, Input, PADDING, Placed};
use super::keep;
use super::snap::{ACROSS, DOWN, cells_for};

/// The least room between an area's edge and what stands next to it.
const CLEAR: f64 = 12.0;

/// The least a part leaves free across its cells: less than elsewhere, so that a part a little
/// over the everyday size doesn't take two.
const MARGIN: f64 = 24.0;

/// How far a block's drawing sticks out past its cells on each side, in pixels; less than nothing
/// is room left inside them.
#[derive(Debug, Clone, Copy, Default)]
struct Over {
    main_lo: f64,
    main_hi: f64,
    cross_lo: f64,
    cross_hi: f64,
}

/// The empty cells needed between two neighbours whose edges stick out by these.
fn gap(before: f64, after: f64, cell: f64) -> usize {
    let short = before + after + CLEAR;
    (0..8).find(|&n| count(n) * cell >= short).unwrap_or(8)
}

/// How often the order and the rows are gone over.
const SWEEPS: usize = 4;

/// A part's cells within a block: how far along the way the diagram reads and across it, and
/// how many it takes each way.
#[derive(Debug, Clone, Copy, Default)]
struct At {
    main: usize,
    cross: usize,
}

/// A laid-out area, or one node: its size in cells and where each node in it is.
#[derive(Debug, Clone, Default)]
struct Block {
    main: usize,
    cross: usize,
    over: Over,
    nodes: Vec<(usize, At)>,
}

/// One way of setting a diagram out. Several are tried, and the one that looks best is kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Variant {
    /// The column of the whole diagram at which a second row starts; none when zero.
    pub(super) fold: usize,
    /// Whether an area of more than two columns is folded in two rows.
    pub(super) stack: bool,
    /// Whether what stands level starts in the other order.
    pub(super) flip: bool,
    /// Whether the words of arrows are broken into shorter lines, so columns can stand together.
    pub(super) tight: bool,
}

struct Work<'a> {
    input: &'a Input,
    variant: Variant,
    /// Where each node was across the board on the round before, for ordering towards what is
    /// outside its area.
    before: BTreeMap<usize, f64>,
}

fn cells(length: f64, cell: f64, least: f64) -> usize {
    let found = cells_for(length, cell, least);
    (1..=64).find(|&n| count(n) >= found).unwrap_or(64)
}

fn median(mut of: Vec<f64>) -> Option<f64> {
    of.sort_by(f64::total_cmp);
    of.get(of.len().saturating_sub(1) / 2).copied()
}

/// Which child leads to which: the way more arrows go between the two. Where as many go each
/// way neither is ahead, so they can stand one above the other; unless nothing else leads to
/// one of them, and then it follows the other.
fn leads(links: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let number = |pair: (usize, usize)| links.iter().filter(|l| **l == pair).count();
    let mut found: Vec<(usize, usize)> = Vec::new();
    for &(a, b) in links {
        let (on, back) = (number((a, b)), number((b, a)));
        if on > back && !found.contains(&(a, b)) {
            found.push((a, b));
        }
    }
    for &(a, b) in links {
        let led = |n: usize| found.iter().any(|t| t.1 == n);
        let (on, back) = (number((a, b)), number((b, a)));
        if on != back || (led(a) && led(b)) {
            continue;
        }
        let pair = if led(b) { (b, a) } else { (a, b) };
        if !led(pair.1) {
            found.push(pair);
        }
    }
    found
}

/// A part on its own doesn't push an area further on when something leads to both of them: the
/// two stand one above the other.
fn level_with_parts(children: &[End], leads: &mut Vec<(usize, usize)>) {
    let part = |i: usize| matches!(children.get(i), Some(End::Node(_)));
    let all = leads.clone();
    leads.retain(|&(x, y)| {
        !part(x) || part(y) || !all.iter().any(|t| t.1 == x && all.contains(&(t.0, y)))
    });
}

/// The layer of each child: past everything that leads to it, ways back left out.
fn layers(n: usize, ties: &[(usize, usize)]) -> Vec<usize> {
    let mut forward: Vec<(usize, usize)> = Vec::new();
    let reaches = |forward: &[(usize, usize)], from: usize, to: usize| {
        let mut seen = vec![from];
        let mut next = 0;
        while let Some(&at) = seen.get(next) {
            next = next.saturating_add(1);
            for &(a, b) in forward {
                if a == at && !seen.contains(&b) {
                    seen.push(b);
                }
            }
        }
        seen.contains(&to)
    };
    // In the order written: what would close a ring is a way back.
    for &(a, b) in ties {
        if a != b && !reaches(&forward, b, a) {
            forward.push((a, b));
        }
    }
    let mut layer = vec![0_usize; n];
    for _ in 0..n {
        let mut changed = false;
        for &(a, b) in &forward {
            let want = layer.get(a).map_or(0, |l| l.saturating_add(1));
            if let Some(to) = layer.get_mut(b)
                && *to < want
            {
                *to = want;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // What only feeds something far on stands next to it.
    for node in 0..n {
        if forward.iter().any(|t| t.1 == node) {
            continue;
        }
        let nearest = forward
            .iter()
            .filter(|t| t.0 == node)
            .filter_map(|t| layer.get(t.1))
            .min()
            .copied();
        if let (Some(nearest), Some(own)) = (nearest, layer.get_mut(node)) {
            *own = nearest.saturating_sub(1);
        }
    }
    layer
}

/// Starts for blocks stacked in this order, as near to what each wants as that allows.
fn stacked(sizes: &[usize], wanted: &[f64]) -> Vec<usize> {
    let mut offset = 0.0;
    let offsets: Vec<f64> = sizes
        .iter()
        .map(|&size| {
            let here = offset;
            offset += count(size);
            here
        })
        .collect();
    // Pools of neighbours that would run into each other share the average of what they want.
    let mut pools: Vec<(f64, usize)> = Vec::new();
    for (want, offset) in wanted.iter().zip(&offsets) {
        let mut pool = (want - offset, 1_usize);
        while let Some(&(sum, n)) = pools.last() {
            if sum / count(n) < pool.0 / count(pool.1) {
                break;
            }
            pool = (pool.0 + sum, pool.1.saturating_add(n));
            pools.pop();
        }
        pools.push(pool);
    }
    pools
        .iter()
        .flat_map(|&(sum, n)| std::iter::repeat_n((sum / count(n)).round().max(0.0), n))
        .zip(offsets)
        .map(|(start, offset)| {
            let at = start + offset;
            (0..4_096).find(|&n| count(n) >= at).unwrap_or(4_095)
        })
        .collect()
}

/// A link between two children of one level, from a node in one to a node in the other.
#[derive(Debug, Clone, Copy)]
struct Tie {
    from: usize,
    to: usize,
    source: usize,
    target: usize,
    words: f64,
    back: bool,
}

impl Work<'_> {
    /// The child of `area` that holds a link's end, if one does.
    fn child(&self, children: &[End], end: End) -> Option<usize> {
        self.input
            .chain(end)
            .iter()
            .find_map(|e| children.iter().position(|c| c == e))
    }

    fn children(&self, area: Option<usize>) -> Vec<End> {
        let mut found: Vec<End> = Vec::new();
        for n in 0..self.input.parts.len() {
            let chain = self.input.chain(End::Node(n));
            if let Some(&here) = chain.iter().find(|e| self.input.parent(**e) == area)
                && !found.contains(&here)
            {
                found.push(here);
            }
        }
        found
    }

    /// A node for a link's end: itself, or the first in an area.
    fn node_of(&self, end: End) -> Option<usize> {
        match end {
            End::Node(n) => Some(n),
            End::Area(a) => (0..self.input.parts.len())
                .find(|&n| self.input.chain(End::Node(n)).contains(&End::Area(a))),
        }
    }

    fn size(&self, n: usize) -> (usize, usize) {
        let Some(part) = self.input.parts.get(n) else {
            return (1, 1);
        };
        let wide = cells(part.width, CELL.0, MARGIN);
        let tall = cells(part.height, CELL.1, DOWN);
        if self.input.across {
            (wide, tall)
        } else {
            (tall, wide)
        }
    }

    /// The length of a cell along the way the diagram reads, and across it.
    const fn cell(&self) -> (f64, f64) {
        if self.input.across {
            (CELL.0, CELL.1)
        } else {
            (CELL.1, CELL.0)
        }
    }

    /// The room a node leaves in its own cells.
    fn margins(&self, n: usize) -> Over {
        let Some(part) = self.input.parts.get(n) else {
            return Over::default();
        };
        let (main, cross) = self.size(n);
        let (long, wide) = if self.input.across {
            (part.width, part.height)
        } else {
            (part.height, part.width)
        };
        let (cell_main, cell_cross) = self.cell();
        let along = count(main).mul_add(-cell_main, long) / 2.0;
        let across = count(cross).mul_add(-cell_cross, wide) / 2.0;
        let mut over = Over {
            main_lo: along,
            main_hi: along,
            cross_lo: across,
            cross_hi: across,
        };
        if part.counted {
            // The number stands above the stack and a little past it.
            let (beside, above) = keep::COUNT;
            if self.input.across {
                over.main_hi += beside;
                over.cross_lo += above;
            } else {
                over.main_lo += above;
                over.cross_hi += beside;
            }
        }
        over
    }

    /// An area's edges, round what it holds and no narrower than its name.
    fn framed(&self, area: usize, block: &mut Block, held: Over) {
        let title = self.input.frames.get(area).map_or(0.0, |f| f.title);
        // Left, right, top and bottom as they will be on the board.
        let (cell_main, cell_cross) = self.cell();
        let (mut left, mut right, mut top, mut bottom) = if self.input.across {
            (held.main_lo, held.main_hi, held.cross_lo, held.cross_hi)
        } else {
            (held.cross_lo, held.cross_hi, held.main_lo, held.main_hi)
        };
        if self.input.backwards {
            if self.input.across {
                std::mem::swap(&mut left, &mut right);
            } else {
                std::mem::swap(&mut top, &mut bottom);
            }
        }
        let cells_wide = if self.input.across {
            count(block.main) * cell_main
        } else {
            count(block.cross) * cell_cross
        };
        let short = (title - (cells_wide + left + right)).max(0.0) / 2.0;
        left += short + PADDING;
        right += short + PADDING;
        top += HEADING;
        bottom += PADDING;
        if self.input.backwards {
            if self.input.across {
                std::mem::swap(&mut left, &mut right);
            } else {
                std::mem::swap(&mut top, &mut bottom);
            }
        }
        block.over = if self.input.across {
            Over {
                main_lo: left,
                main_hi: right,
                cross_lo: top,
                cross_hi: bottom,
            }
        } else {
            Over {
                main_lo: top,
                main_hi: bottom,
                cross_lo: left,
                cross_hi: right,
            }
        };
    }

    /// Where a node is across its block.
    fn port(block: &Block, node: usize) -> f64 {
        block
            .nodes
            .iter()
            .find(|(n, _)| *n == node)
            .map_or(0.0, |(_, at)| count(at.cross))
    }

    fn lay(&self, area: Option<usize>, deep: usize) -> Block {
        let children = self.children(area);
        let blocks: Vec<Block> = children
            .iter()
            .map(|&child| match child {
                End::Node(n) => {
                    let (main, cross) = self.size(n);
                    Block {
                        main,
                        cross,
                        over: self.margins(n),
                        nodes: vec![(n, At::default())],
                    }
                }
                End::Area(a) if deep < 6 => self.lay(Some(a), deep.saturating_add(1)),
                End::Area(_) => Block::default(),
            })
            .collect();
        let ties: Vec<Tie> = self
            .input
            .links
            .iter()
            .filter_map(|link| {
                let (from, to) = (
                    self.child(&children, link.from)?,
                    self.child(&children, link.to)?,
                );
                let words = if self.input.across {
                    link.words.0
                } else {
                    link.words.1
                };
                (from != to).then_some(Tie {
                    from,
                    to,
                    source: self.node_of(link.from)?,
                    target: self.node_of(link.to)?,
                    words,
                    back: link.back,
                })
            })
            .collect();
        self.place(area, &children, &blocks, &ties)
    }

    /// Whether an arrow comes to a node of an area from outside it.
    fn fed_from_outside(&self, area: Option<usize>, child: End) -> bool {
        let Some(area) = area.map(End::Area) else {
            return false;
        };
        matches!(child, End::Node(_))
            && self.input.links.iter().any(|l| {
                let (from, to) = if l.back {
                    (l.to, l.from)
                } else {
                    (l.from, l.to)
                };
                to == child && !self.input.chain(from).contains(&area)
            })
    }

    /// Where an area's parts are pulled to by what they are joined to outside it.
    fn outside(&self, area: Option<usize>, block: &Block) -> Option<f64> {
        let inside = |n: usize| block.nodes.iter().any(|(m, _)| *m == n);
        area?;
        median(
            self.input
                .links
                .iter()
                .filter_map(|l| {
                    let (a, b) = (self.node_of(l.from)?, self.node_of(l.to)?);
                    match (inside(a), inside(b)) {
                        (true, false) => self.before.get(&b).copied(),
                        (false, true) => self.before.get(&a).copied(),
                        _ => None,
                    }
                })
                .collect(),
        )
    }

    fn place(
        &self,
        area: Option<usize>,
        children: &[End],
        blocks: &[Block],
        ties: &[Tie],
    ) -> Block {
        let n = blocks.len();
        let pairs: Vec<(usize, usize)> = ties
            .iter()
            .map(|t| {
                if t.back {
                    (t.to, t.from)
                } else {
                    (t.from, t.to)
                }
            })
            .collect();
        let mut leads = leads(&pairs);
        if area.is_none() {
            level_with_parts(children, &mut leads);
        }
        let mut layer = layers(n, &leads);
        // A store that the outside fills as well stands near the way in, not at the far end.
        for (i, l) in layer.iter_mut().enumerate() {
            let ends_here = !leads.iter().any(|t| t.0 == i);
            if ends_here
                && children
                    .get(i)
                    .is_some_and(|c| self.fed_from_outside(area, *c))
            {
                *l = (*l).min(1);
            }
        }
        // Parts that nothing joins stand in one line across, or two when there are many.
        if ties.is_empty() && n > 5 {
            for (i, l) in layer.iter_mut().enumerate() {
                *l = usize::from(i >= n.div_ceil(2));
            }
        }
        let deepest = layer.iter().copied().max().unwrap_or(0);
        let mut columns: Vec<Vec<usize>> = vec![Vec::new(); deepest.saturating_add(1)];
        for (i, &l) in layer.iter().enumerate() {
            if let Some(column) = columns.get_mut(l) {
                column.push(i);
            }
        }
        let cross = self.rows(area, children, blocks, ties, &columns, &layer);
        self.settle(area, blocks, ties, &columns, &layer, &cross)
    }

    /// Where each child stands across its column: the order and the rows that let arrows run
    /// level.
    fn rows(
        &self,
        area: Option<usize>,
        children: &[End],
        blocks: &[Block],
        ties: &[Tie],
        columns: &[Vec<usize>],
        layer: &[usize],
    ) -> Vec<usize> {
        let n = blocks.len();
        // Each starts where the one before it in its column ends.
        let mut cross = vec![0_usize; n];
        let cell = self.cell().1;
        let restack = |column: &[usize], wanted: &[f64], cross: &mut Vec<usize>| {
            let sizes: Vec<usize> = column
                .iter()
                .enumerate()
                .filter_map(|(at, &i)| {
                    let block = blocks.get(i)?;
                    let next = column
                        .get(at.saturating_add(1))
                        .and_then(|&j| blocks.get(j));
                    let room = next.map_or(0, |n| gap(block.over.cross_hi, n.over.cross_lo, cell));
                    Some(block.cross.saturating_add(room))
                })
                .collect();
            for (&i, at) in column.iter().zip(stacked(&sizes, wanted)) {
                if let Some(slot) = cross.get_mut(i) {
                    *slot = at;
                }
            }
        };
        for column in columns {
            let mut first = column.clone();
            if self.variant.flip {
                first.reverse();
            }
            restack(&first, &vec![0.0; first.len()], &mut cross);
        }
        let port = |i: usize, node: usize| blocks.get(i).map_or(0.0, |b| Self::port(b, node));
        for sweep in 0..SWEEPS.saturating_mul(2) {
            let onward = (sweep % 2 == 0) != self.variant.flip;
            let mut order: Vec<usize> = (0..columns.len()).collect();
            if !onward {
                order.reverse();
            }
            for c in order {
                let Some(column) = columns.get(c) else {
                    continue;
                };
                let mut keyed: Vec<(f64, usize)> = column
                    .iter()
                    .map(|&i| {
                        // Where it would have to start for its arrows to run level.
                        let pulls: Vec<f64> = ties
                            .iter()
                            .filter_map(|t| {
                                let (mine, theirs, own, other) = if t.to == i {
                                    (t.to, t.from, t.target, t.source)
                                } else if t.from == i {
                                    (t.from, t.to, t.source, t.target)
                                } else {
                                    return None;
                                };
                                let near = if onward {
                                    layer.get(theirs) < layer.get(mine)
                                } else {
                                    layer.get(theirs) > layer.get(mine)
                                };
                                near.then(|| {
                                    count(cross.get(theirs).copied().unwrap_or(0))
                                        + port(theirs, other)
                                        - port(mine, own)
                                })
                            })
                            .collect();
                        let want = median(pulls)
                            .or_else(|| {
                                blocks
                                    .get(i)
                                    .and_then(|b| {
                                        self.outside(
                                            children.get(i).and_then(|c| match c {
                                                End::Area(a) => Some(*a),
                                                End::Node(_) => area,
                                            }),
                                            b,
                                        )
                                    })
                                    .map(|at| at / if self.input.across { CELL.1 } else { CELL.0 })
                            })
                            .unwrap_or_else(|| count(cross.get(i).copied().unwrap_or(0)));
                        (want, i)
                    })
                    .collect();
                keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
                let ordered: Vec<usize> = keyed.iter().map(|k| k.1).collect();
                let wanted: Vec<f64> = keyed.iter().map(|k| k.0).collect();
                restack(&ordered, &wanted, &mut cross);
            }
        }
        cross
    }

    /// The columns side by side as one block, folded into two rows where this way of setting it
    /// out says so.
    fn settle(
        &self,
        area: Option<usize>,
        blocks: &[Block],
        ties: &[Tie],
        columns: &[Vec<usize>],
        layer: &[usize],
        cross: &[usize],
    ) -> Block {
        let cell = self.cell();
        let fold = match area {
            None => self.variant.fold,
            Some(_) if self.variant.stack && columns.len() > 2 => columns.len().div_ceil(2),
            Some(_) => 0,
        };
        let row = |from: usize, to: usize| self.row(blocks, ties, columns, layer, cross, from..to);
        let mut found = if fold == 0 || fold >= columns.len() {
            row(0, columns.len())
        } else {
            let (first, mut second) = (row(0, fold), row(fold, columns.len()));
            let below = Self::held(cell, blocks, &first).cross_hi;
            let above = Self::held(cell, blocks, &second).cross_lo;
            // Arrows from one row to the other need a lane, with room for words.
            let down = first.cross.saturating_add(gap(below, above, cell.1).max(1));
            for (_, at) in &mut second.nodes {
                at.cross = at.cross.saturating_add(down);
            }
            let mut both = first;
            both.main = both.main.max(second.main);
            both.cross = down.saturating_add(second.cross);
            both.nodes.extend(second.nodes);
            both
        };
        if let Some(area) = area {
            let held = Self::held(cell, blocks, &found);
            self.framed(area, &mut found, held);
        }
        found
    }

    /// Some of the columns side by side, with a lane where words have to fit.
    fn row(
        &self,
        blocks: &[Block],
        ties: &[Tie],
        columns: &[Vec<usize>],
        layer: &[usize],
        cross: &[usize],
        span: Range<usize>,
    ) -> Block {
        let cell = self.cell();
        let top = columns
            .get(span.clone())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|&i| cross.get(i).copied())
            .min()
            .unwrap_or(0);
        let mut found = Block::default();
        let mut start = 0_usize;
        // How far the column before sticks out past where this one starts.
        let mut before = f64::MIN;
        for c in span.clone() {
            let Some(column) = columns.get(c) else {
                continue;
            };
            let held = column.iter().filter_map(|&i| blocks.get(i));
            let wide = held.clone().map(|b| b.main).max().unwrap_or(0);
            let near = held
                .clone()
                .map(|b| b.over.main_lo)
                .fold(f64::MIN, f64::max);
            if c > span.start {
                // Words between two neighbouring columns need the room between the two parts.
                let crowded = ties.iter().any(|t| {
                    let (a, b) = (
                        layer.get(t.from).copied().unwrap_or(0),
                        layer.get(t.to).copied().unwrap_or(0),
                    );
                    let here = a.min(b).saturating_add(1) == c && a.max(b) == c;
                    let run = -(self.margins(t.source).main_lo + self.margins(t.target).main_lo);
                    // The arrow stops short of both its ends.
                    here && t.words + 12.0 > run
                });
                start = start.saturating_add(usize::from(crowded).max(gap(before, near, cell.0)));
            }
            before = held
                .map(|b| count(wide.saturating_sub(b.main)).mul_add(-cell.0, b.over.main_hi))
                .fold(f64::MIN, f64::max);
            for &i in column {
                let Some(block) = blocks.get(i) else { continue };
                let at = cross.get(i).copied().unwrap_or(0).saturating_sub(top);
                found.cross = found.cross.max(at.saturating_add(block.cross));
                found.nodes.extend(block.nodes.iter().map(|&(node, inner)| {
                    (
                        node,
                        At {
                            main: start.saturating_add(inner.main),
                            cross: at.saturating_add(inner.cross),
                        },
                    )
                }));
            }
            start = start.saturating_add(wide);
        }
        found.main = start;
        found
    }

    /// How far what is in a block sticks out past the block's cells.
    fn held(cell: (f64, f64), blocks: &[Block], whole: &Block) -> Over {
        let mut over = Over {
            main_lo: f64::MIN,
            main_hi: f64::MIN,
            cross_lo: f64::MIN,
            cross_hi: f64::MIN,
        };
        for child in blocks {
            let Some(&(node, inner)) = child.nodes.first() else {
                continue;
            };
            let Some(&(_, at)) = whole.nodes.iter().find(|(n, _)| *n == node) else {
                continue;
            };
            let main = at.main.saturating_sub(inner.main);
            let cross = at.cross.saturating_sub(inner.cross);
            let main_left = whole.main.saturating_sub(main.saturating_add(child.main));
            let cross_left = whole
                .cross
                .saturating_sub(cross.saturating_add(child.cross));
            over.main_lo = over
                .main_lo
                .max(count(main).mul_add(-cell.0, child.over.main_lo));
            over.main_hi = over
                .main_hi
                .max(count(main_left).mul_add(-cell.0, child.over.main_hi));
            over.cross_lo = over
                .cross_lo
                .max(count(cross).mul_add(-cell.1, child.over.cross_lo));
            over.cross_hi = over
                .cross_hi
                .max(count(cross_left).mul_add(-cell.1, child.over.cross_hi));
        }
        over
    }

    fn placed(&self, block: &Block) -> Placed {
        let mut parts = vec![Rect::default(); self.input.parts.len()];
        for &(node, at) in &block.nodes {
            let (main, cross) = self.size(node);
            // A diagram that reads backwards is the same one, mirrored.
            let along = if self.input.backwards {
                block.main.saturating_sub(at.main.saturating_add(main))
            } else {
                at.main
            };
            let (column, row, wide, tall) = if self.input.across {
                (along, at.cross, main, cross)
            } else {
                (at.cross, along, cross, main)
            };
            if let (Some(rect), Some(part)) = (parts.get_mut(node), self.input.parts.get(node)) {
                let middle = |at: usize, span: usize, cell: f64, length: f64| {
                    count(at)
                        .mul_add(cell, count(span).mul_add(cell, -length) / 2.0)
                        .round()
                };
                *rect = Rect::new(
                    middle(column, wide, CELL.0, part.width),
                    middle(row, tall, CELL.1, part.height),
                    part.width,
                    part.height,
                );
            }
        }
        let known: Vec<Option<Rect>> = parts.iter().copied().map(Some).collect();
        let right = parts.iter().map(|r| Rect::right(*r)).fold(0.0, f64::max);
        // An area with nothing in it goes after everything.
        let empty: Vec<Option<Rect>> = (0..self.input.frames.len())
            .map(|a| {
                let x = count(a).mul_add(CELL.0, right + ACROSS);
                Some(Rect::new(x, 0.0, CELL.0 - ACROSS, CELL.1 - DOWN))
            })
            .collect();
        let frames = keep::frames(self.input, &known, &empty)
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect();
        Placed {
            parts,
            frames,
            rows: Vec::new(),
        }
    }
}

/// The furthest parts are moved apart to make room for words between two areas: less than
/// leaves a part's own cell.
const MOST_ROOM: f64 = 90.0;

/// Words on an arrow between two areas that stand side by side need the room between their edges.
/// Where there is too little, everything before the gap moves back a little, within its cells.
fn make_room(input: &Input, placed: &mut Placed) {
    if !input.across {
        return;
    }
    for link in &input.links {
        // Each end as it is seen from between the two, and the thing in it that the arrow is on.
        let seen = |end: End, other: End| {
            let apart = input.chain(other);
            let outer = input
                .chain(end)
                .into_iter()
                .rev()
                .find(|e| !apart.contains(e))
                .unwrap_or(end);
            let rect = |of: End| match of {
                End::Node(n) => placed.parts.get(n).copied(),
                End::Area(a) => placed.frames.get(a).copied(),
            };
            rect(outer).zip(rect(end))
        };
        let (Some(one), Some(other)) = (seen(link.from, link.to), seen(link.to, link.from)) else {
            continue;
        };
        let ((left, from), (right, to)) = if one.0.x <= other.0.x {
            (one, other)
        } else {
            (other, one)
        };
        let gap = right.x - left.right();
        // With room to spare the arrow finds a place for them itself.
        if link.words.0 <= 0.0 || gap <= 0.0 || gap >= link.words.0 + 8.0 {
            continue;
        }
        // The words are written halfway between the two things, and have to stay between the
        // edges. Their width is what was counted for them without the air round it.
        let wide = link.words.0 - 12.0;
        let ends = from.right() + to.x;
        let short = 2.0_f64
            .mul_add(-right.x, ends + wide)
            .max(2.0_f64.mul_add(left.right(), wide) - ends)
            .min(MOST_ROOM)
            .ceil();
        if short <= 0.0 {
            continue;
        }
        let before = right.x;
        for part in &mut placed.parts {
            if part.centre().0 < before {
                part.x -= short;
            }
        }
        let known: Vec<Option<Rect>> = placed.parts.iter().copied().map(Some).collect();
        let empty: Vec<Option<Rect>> = placed.frames.iter().copied().map(Some).collect();
        placed.frames = keep::frames(input, &known, &empty)
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect();
    }
}

/// Lays the whole graph out, cell corners at whole numbers of cells from zero.
pub(super) fn arrange(input: &Input, variant: Variant) -> Placed {
    let mut work = Work {
        input,
        variant,
        before: BTreeMap::new(),
    };
    let first = work.placed(&work.lay(None, 0));
    // Once more, each area's parts put in order towards what is outside it.
    for (n, rect) in first.parts.iter().enumerate() {
        let (x, y) = rect.centre();
        work.before.insert(n, if input.across { y } else { x });
    }
    let mut placed = work.placed(&work.lay(None, 0));
    make_room(input, &mut placed);
    placed
}
