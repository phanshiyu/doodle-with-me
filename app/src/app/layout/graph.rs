//! A layered layout for graphs with areas inside areas. Each area is laid out by itself and is
//! then one large part of what holds it, so an area holds its parts and nothing overlaps.

use std::collections::BTreeSet;

use crate::scene::Rect;

use super::geometry::count;

/// Between two parts side by side, and between one layer and the next.
const BESIDE: f64 = 50.0;
const BETWEEN: f64 = 80.0;
/// The room an area keeps round its parts, and at its top for its title.
pub(super) const PADDING: f64 = 28.0;
pub(super) const HEADING: f64 = 52.0;
/// Between parts that nothing connects.
const LOOSE: f64 = 40.0;
/// How often the layers are put in order, and then lined up.
const SWEEPS: usize = 8;

#[derive(Debug, Clone, Copy)]
pub(super) struct Part {
    pub(super) width: f64,
    pub(super) height: f64,
    /// The area it is in.
    pub(super) area: Option<usize>,
    /// A dot or plain words, which stay the size they are.
    pub(super) still: bool,
    /// A stack with its number above its top right corner, which an area has to leave room for.
    pub(super) counted: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Frame {
    pub(super) parent: Option<usize>,
    /// The room its title needs.
    pub(super) title: f64,
    /// Its own direction, when it has one: across or down.
    pub(super) across: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum End {
    Node(usize),
    Area(usize),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Link {
    pub(super) from: End,
    pub(super) to: End,
    /// The room the words on it need.
    pub(super) words: (f64, f64),
    /// The work goes against the arrow: a consumer pointing at its queue.
    pub(super) back: bool,
}

#[derive(Debug, Default)]
pub(super) struct Input {
    /// The most letters on a line of an arrow's words.
    pub(super) most: usize,
    /// Whether a part may be given a count later, and so grow a stack: in a flowchart.
    pub(super) countable: bool,
    pub(super) across: bool,
    /// Right to left, or bottom to top.
    pub(super) backwards: bool,
    pub(super) parts: Vec<Part>,
    pub(super) frames: Vec<Frame>,
    pub(super) links: Vec<Link>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Placed {
    pub(super) parts: Vec<Rect>,
    pub(super) frames: Vec<Rect>,
    /// The row each part is in, for a graph folded into rows; else empty.
    pub(super) rows: Vec<usize>,
}

impl Input {
    pub(super) fn parent(&self, end: End) -> Option<usize> {
        match end {
            End::Node(n) => self.parts.get(n).and_then(|p| p.area),
            End::Area(a) => self.frames.get(a).and_then(|f| f.parent),
        }
    }

    /// The end itself, then what holds it, out to the top.
    pub(super) fn chain(&self, end: End) -> Vec<End> {
        let mut chain = vec![end];
        let mut at = end;
        while let Some(parent) = self.parent(at) {
            let next = End::Area(parent);
            if chain.contains(&next) {
                break;
            }
            chain.push(next);
            at = next;
        }
        chain
    }
}

/// One thing of a level, in the level's own terms: across the layers and along them.
#[derive(Debug, Clone, Copy)]
struct Block {
    cross: f64,
    main: f64,
}

/// A link between two things of a level.
#[derive(Debug, Clone, Copy)]
struct Tie {
    from: usize,
    to: usize,
    words: (f64, f64),
}

/// Turns ties round until there is no way back to where one started.
fn acyclic(n: usize, ties: &[Tie]) -> Vec<Tie> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, tie) in ties.iter().enumerate() {
        if let Some(list) = out.get_mut(tie.from) {
            list.push(i);
        }
    }
    let mut state = vec![0_u8; n];
    let mut reversed = BTreeSet::new();
    for root in 0..n {
        if state.get(root) != Some(&0) {
            continue;
        }
        let mut stack = vec![(root, 0_usize)];
        if let Some(s) = state.get_mut(root) {
            *s = 1;
        }
        while let Some((node, next)) = stack.pop() {
            let Some(&index) = out.get(node).and_then(|l| l.get(next)) else {
                if let Some(s) = state.get_mut(node) {
                    *s = 2;
                }
                continue;
            };
            stack.push((node, next.saturating_add(1)));
            let Some(tie) = ties.get(index) else { continue };
            match state.get(tie.to) {
                Some(0) => {
                    if let Some(s) = state.get_mut(tie.to) {
                        *s = 1;
                    }
                    stack.push((tie.to, 0));
                }
                Some(1) => {
                    reversed.insert(index);
                }
                _ => {}
            }
        }
    }
    ties.iter()
        .enumerate()
        .map(|(i, &tie)| {
            if reversed.contains(&i) {
                Tie {
                    from: tie.to,
                    to: tie.from,
                    ..tie
                }
            } else {
                tie
            }
        })
        .collect()
}

/// The layer of each: as far from a start as the longest way there.
fn layers(n: usize, ties: &[Tie]) -> Vec<usize> {
    let mut layer = vec![0_usize; n];
    for _ in 0..n {
        let mut changed = false;
        for tie in ties {
            let want = layer.get(tie.from).map_or(0, |l| l.saturating_add(1));
            if let Some(to) = layer.get_mut(tie.to)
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
    // A start that only feeds something far off goes next to it.
    for node in 0..n {
        if ties.iter().any(|t| t.to == node) {
            continue;
        }
        let nearest = ties
            .iter()
            .filter(|t| t.from == node)
            .filter_map(|t| layer.get(t.to))
            .min()
            .copied();
        if let (Some(nearest), Some(own)) = (nearest, layer.get_mut(node)) {
            *own = nearest.saturating_sub(1);
        }
    }
    layer
}

/// A node of the layered drawing: a part, or a point a long link passes through.
#[derive(Debug, Clone, Copy)]
struct Slot {
    cross: f64,
    main: f64,
    /// Which block, when it is one.
    block: Option<usize>,
}

struct Drawing {
    slots: Vec<Slot>,
    rows: Vec<Vec<usize>>,
    above: Vec<Vec<usize>>,
    below: Vec<Vec<usize>>,
}

impl Drawing {
    fn new(blocks: &[Block], ties: &[Tie]) -> Self {
        let layer = layers(blocks.len(), ties);
        let deepest = layer.iter().copied().max().unwrap_or(0);
        let mut drawing = Self {
            slots: Vec::new(),
            rows: vec![Vec::new(); deepest.saturating_add(1)],
            above: Vec::new(),
            below: Vec::new(),
        };
        for (i, block) in blocks.iter().enumerate() {
            drawing.slot(
                Slot {
                    cross: block.cross,
                    main: block.main,
                    block: Some(i),
                },
                layer.get(i).copied().unwrap_or(0),
            );
        }
        for tie in ties {
            let (Some(&a), Some(&b)) = (layer.get(tie.from), layer.get(tie.to)) else {
                continue;
            };
            let mut last = tie.from;
            for at in a.saturating_add(1)..b {
                // The words go at the middle of a long link, and it has to have room for them.
                let middle = at == a.midpoint(b);
                let next = drawing.slot(
                    Slot {
                        cross: if middle { tie.words.0.max(12.0) } else { 12.0 },
                        main: 0.0,
                        block: None,
                    },
                    at,
                );
                drawing.link(last, next);
                last = next;
            }
            drawing.link(last, tie.to);
        }
        drawing
    }

    fn slot(&mut self, slot: Slot, row: usize) -> usize {
        let at = self.slots.len();
        self.slots.push(slot);
        self.above.push(Vec::new());
        self.below.push(Vec::new());
        if let Some(row) = self.rows.get_mut(row) {
            row.push(at);
        }
        at
    }

    fn link(&mut self, from: usize, to: usize) {
        if let Some(list) = self.below.get_mut(from) {
            list.push(to);
        }
        if let Some(list) = self.above.get_mut(to) {
            list.push(from);
        }
    }

    fn places(&self) -> Vec<usize> {
        let mut place = vec![0_usize; self.slots.len()];
        for row in &self.rows {
            for (i, &slot) in row.iter().enumerate() {
                if let Some(p) = place.get_mut(slot) {
                    *p = i;
                }
            }
        }
        place
    }

    fn crossings(&self) -> usize {
        let place = self.places();
        let at = |slot: usize| place.get(slot).copied().unwrap_or(0);
        let mut total = 0_usize;
        for row in &self.rows {
            let ends: Vec<(usize, usize)> = row
                .iter()
                .enumerate()
                .flat_map(|(i, &slot)| {
                    self.below
                        .get(slot)
                        .into_iter()
                        .flatten()
                        .map(move |&next| (i, at(next)))
                })
                .collect();
            for (i, a) in ends.iter().enumerate() {
                for b in ends.iter().skip(i.saturating_add(1)) {
                    if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                        total = total.saturating_add(1);
                    }
                }
            }
        }
        total
    }

    /// Puts each layer in the order of where its neighbours are, keeping the best order found.
    fn order(&mut self) {
        let mut best = self.rows.clone();
        let mut fewest = self.crossings();
        for sweep in 0..SWEEPS {
            let down = sweep % 2 == 0;
            let mut order: Vec<usize> = (0..self.rows.len()).collect();
            if !down {
                order.reverse();
            }
            for r in order {
                let place = self.places();
                let near = if down { &self.above } else { &self.below };
                let Some(row) = self.rows.get(r) else {
                    continue;
                };
                let mut keyed: Vec<(f64, usize, usize)> = row
                    .iter()
                    .enumerate()
                    .map(|(i, &slot)| {
                        let of = near.get(slot).map_or(&[][..], Vec::as_slice);
                        let sum: f64 = of
                            .iter()
                            .map(|&n| count(place.get(n).copied().unwrap_or(0)))
                            .sum();
                        let key = if of.is_empty() {
                            count(i)
                        } else {
                            sum / count(of.len())
                        };
                        (key, i, slot)
                    })
                    .collect();
                keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                if let Some(row) = self.rows.get_mut(r) {
                    *row = keyed.into_iter().map(|k| k.2).collect();
                }
            }
            let now = self.crossings();
            if now < fewest {
                fewest = now;
                best.clone_from(&self.rows);
            }
        }
        self.rows = best;
    }

    /// The middle of each slot across the layers: as near to its neighbours as the order and the
    /// room allow.
    fn line_up(&self) -> Vec<f64> {
        let size = |slot: usize| self.slots.get(slot).map_or(0.0, |s| s.cross);
        let mut middle = vec![0.0_f64; self.slots.len()];
        for row in &self.rows {
            let mut at = 0.0;
            for &slot in row {
                if let Some(m) = middle.get_mut(slot) {
                    *m = at + size(slot) / 2.0;
                }
                at += size(slot) + BESIDE;
            }
        }
        for sweep in 0..SWEEPS {
            let down = sweep % 2 == 0;
            let mut order: Vec<usize> = (0..self.rows.len()).collect();
            if !down {
                order.reverse();
            }
            for r in order {
                let Some(row) = self.rows.get(r) else {
                    continue;
                };
                let near = if down { &self.above } else { &self.below };
                let wanted: Vec<f64> = row
                    .iter()
                    .map(|&slot| {
                        let mut of: Vec<f64> = near
                            .get(slot)
                            .into_iter()
                            .flatten()
                            .filter_map(|&n| middle.get(n).copied())
                            .collect();
                        // The last sweeps look both ways, so a parent sits over its children.
                        if sweep >= SWEEPS.saturating_sub(2) || of.is_empty() {
                            let other = if down { &self.below } else { &self.above };
                            of.extend(
                                other
                                    .get(slot)
                                    .into_iter()
                                    .flatten()
                                    .filter_map(|&n| middle.get(n).copied()),
                            );
                        }
                        if of.is_empty() {
                            middle.get(slot).copied().unwrap_or(0.0)
                        } else {
                            of.iter().sum::<f64>() / count(of.len())
                        }
                    })
                    .collect();
                for (&slot, at) in row.iter().zip(nearest(row, &wanted, size)) {
                    if let Some(m) = middle.get_mut(slot) {
                        *m = at;
                    }
                }
            }
        }
        middle
    }
}

/// The places nearest to what is wanted that keep the order and the room between: pool adjacent
/// violators on the places with the room taken off.
fn nearest(row: &[usize], wanted: &[f64], size: impl Fn(usize) -> f64) -> Vec<f64> {
    let mut offsets = Vec::with_capacity(row.len());
    let mut offset = 0.0;
    let mut last: Option<f64> = None;
    for &slot in row {
        let half = size(slot) / 2.0;
        if let Some(before) = last {
            offset += before + half + BESIDE;
        }
        offsets.push(offset);
        last = Some(half);
    }
    // Each pool is the sum of what it wants and how many are in it.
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
        .flat_map(|&(sum, n)| std::iter::repeat_n(sum / count(n), n))
        .zip(offsets)
        .map(|(start, offset)| start + offset)
        .collect()
}

/// One connected group of a level: the corners of its blocks, and its size.
fn layered(blocks: &[Block], ties: &[Tie]) -> (Vec<(f64, f64)>, Block) {
    let ties = acyclic(blocks.len(), ties);
    let mut drawing = Drawing::new(blocks, &ties);
    drawing.order();
    let middle = drawing.line_up();
    let layer = layers(blocks.len(), &ties);
    let tall: Vec<f64> = drawing
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .filter_map(|&s| drawing.slots.get(s))
                .map(|s| s.main)
                .fold(0.0, f64::max)
        })
        .collect();
    let mut start = Vec::with_capacity(tall.len());
    let mut at = 0.0;
    for (r, height) in tall.iter().enumerate() {
        start.push(at);
        // Words on the links that cross this gap need room in it.
        let words = ties
            .iter()
            .filter(|t| {
                layer.get(t.from).is_some_and(|&a| a <= r)
                    && layer.get(t.to).is_some_and(|&b| b > r)
                    && layer
                        .get(t.from)
                        .zip(layer.get(t.to))
                        .is_some_and(|(&a, &b)| r == a.midpoint(b))
            })
            .map(|t| t.words.1)
            .fold(0.0, f64::max);
        at += height + BETWEEN.max(words + 60.0);
    }
    let mut corners = vec![(0.0, 0.0); blocks.len()];
    let mut low = f64::MAX;
    for (r, row) in drawing.rows.iter().enumerate() {
        for &s in row {
            let Some(slot) = drawing.slots.get(s) else {
                continue;
            };
            let m = middle.get(s).copied().unwrap_or(0.0);
            low = low.min(m - slot.cross / 2.0);
            if let Some(corner) = slot.block.and_then(|b| corners.get_mut(b)) {
                let top = start.get(r).copied().unwrap_or(0.0)
                    + (tall.get(r).copied().unwrap_or(0.0) - slot.main) / 2.0;
                *corner = (m - slot.cross / 2.0, top);
            }
        }
    }
    let low = if low < f64::MAX { low } else { 0.0 };
    let mut size = Block {
        cross: 0.0,
        main: 0.0,
    };
    for (corner, block) in corners.iter_mut().zip(blocks) {
        corner.0 -= low;
        size.cross = size.cross.max(corner.0 + block.cross);
        size.main = size.main.max(corner.1 + block.main);
    }
    (corners, size)
}

/// Which blocks are joined to which, directly or through others.
fn groups(n: usize, ties: &[Tie]) -> Vec<usize> {
    let mut group: Vec<usize> = (0..n).collect();
    for _ in 0..n {
        let mut changed = false;
        for tie in ties {
            let (a, b) = (group.get(tie.from).copied(), group.get(tie.to).copied());
            if let (Some(a), Some(b)) = (a, b)
                && a != b
            {
                for g in &mut group {
                    if *g == a.max(b) {
                        *g = a.min(b);
                    }
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    group
}

/// The corners of a level's blocks: each joined group laid out in layers, the groups side by side,
/// and what nothing joins in a tidy block of its own.
fn level(blocks: &[Block], ties: &[Tie]) -> Vec<(f64, f64)> {
    let group = groups(blocks.len(), ties);
    let mut corners = vec![(0.0, 0.0); blocks.len()];
    let mut alone = Vec::new();
    let mut across = 0.0;
    let mut deep: f64 = 0.0;
    for root in 0..blocks.len() {
        let members: Vec<usize> = (0..blocks.len())
            .filter(|&i| group.get(i) == Some(&root))
            .collect();
        match members.as_slice() {
            [] => continue,
            [one] => {
                alone.push(*one);
                continue;
            }
            _ => {}
        }
        let local = |i: usize| members.iter().position(|&m| m == i);
        let own: Vec<Block> = members
            .iter()
            .filter_map(|&i| blocks.get(i).copied())
            .collect();
        let joined: Vec<Tie> = ties
            .iter()
            .filter_map(|t| {
                Some(Tie {
                    from: local(t.from)?,
                    to: local(t.to)?,
                    words: t.words,
                })
            })
            .collect();
        let (placed, size) = layered(&own, &joined);
        for (&member, (cross, main)) in members.iter().zip(placed) {
            if let Some(corner) = corners.get_mut(member) {
                *corner = (across + cross, main);
            }
        }
        across += size.cross + BESIDE;
        deep = deep.max(size.main);
    }
    // What nothing joins: a few to a row, so that ten services don't make one long line.
    let columns = if alone.len() <= 4 {
        alone.len()
    } else {
        (1..=5_usize)
            .find(|&c| c.saturating_mul(c) >= alone.len())
            .unwrap_or(5)
    };
    let mut main = if across > 0.0 { deep + BETWEEN } else { 0.0 };
    for row in alone.chunks(columns.max(1)) {
        let mut at = 0.0;
        let tall = row
            .iter()
            .filter_map(|&i| blocks.get(i))
            .map(|b| b.main)
            .fold(0.0, f64::max);
        for &i in row {
            let Some(block) = blocks.get(i) else { continue };
            if let Some(corner) = corners.get_mut(i) {
                *corner = (at, main + (tall - block.main) / 2.0);
            }
            at += block.cross + LOOSE;
        }
        main += tall + LOOSE;
    }
    corners
}

struct Level<'a> {
    input: &'a Input,
    placed: Placed,
}

impl Level<'_> {
    /// Lays out what is directly in `area`, its corners from zero, and gives the size of it all.
    fn solve(&mut self, area: Option<usize>, across: bool, deep: usize) -> (f64, f64) {
        let across = area
            .and_then(|a| self.input.frames.get(a))
            .and_then(|f| f.across)
            .unwrap_or(across);
        let mut ends: Vec<End> = Vec::new();
        // Parts and areas in the order their first part was written.
        for n in 0..self.input.parts.len() {
            let chain = self.input.chain(End::Node(n));
            let here = chain
                .iter()
                .find(|e| self.input.parent(**e) == area)
                .copied();
            if let Some(here) = here
                && !ends.contains(&here)
            {
                ends.push(here);
            }
        }
        for (a, frame) in self.input.frames.iter().enumerate() {
            if frame.parent == area && !ends.contains(&End::Area(a)) {
                ends.push(End::Area(a));
            }
        }
        let sizes: Vec<(f64, f64)> = ends
            .iter()
            .map(|&end| match end {
                End::Node(n) => self
                    .input
                    .parts
                    .get(n)
                    .map_or((0.0, 0.0), |p| (p.width, p.height)),
                End::Area(a) => {
                    let title = self.input.frames.get(a).map_or(0.0, |f| f.title);
                    let (w, h) = if deep < 8 {
                        self.solve(Some(a), across, deep.saturating_add(1))
                    } else {
                        (0.0, 0.0)
                    };
                    let size = (
                        2.0_f64
                            .mul_add(PADDING, w)
                            .max(2.0_f64.mul_add(PADDING, title)),
                        (h + HEADING + PADDING).max(HEADING + 40.0),
                    );
                    if let Some(rect) = self.placed.frames.get_mut(a) {
                        *rect = Rect::new(0.0, 0.0, size.0, size.1);
                    }
                    size
                }
            })
            .collect();
        let at = |end: End| {
            self.input
                .chain(end)
                .iter()
                .find_map(|e| ends.iter().position(|here| here == e))
        };
        let turn = |(w, h): (f64, f64)| if across { (h, w) } else { (w, h) };
        let blocks: Vec<Block> = sizes
            .iter()
            .map(|&size| {
                let (cross, main) = turn(size);
                Block { cross, main }
            })
            .collect();
        let ties: Vec<Tie> = self
            .input
            .links
            .iter()
            .filter_map(|link| {
                let (from, to) = (at(link.from)?, at(link.to)?);
                (from != to).then(|| Tie {
                    from,
                    to,
                    words: turn(link.words),
                })
            })
            .collect();
        let corners = level(&blocks, &ties);
        let (mut width, mut height) = (0.0_f64, 0.0_f64);
        for ((&end, &size), corner) in ends.iter().zip(&sizes).zip(corners) {
            let (x, y) = turn(corner);
            let rect = Rect::new(x.round(), y.round(), size.0, size.1);
            width = width.max(x + size.0);
            height = height.max(y + size.1);
            match end {
                End::Node(n) => {
                    if let Some(place) = self.placed.parts.get_mut(n) {
                        *place = rect;
                    }
                }
                End::Area(a) => {
                    if let Some(place) = self.placed.frames.get_mut(a) {
                        *place = rect;
                    }
                }
            }
        }
        (width, height)
    }

    /// Turns places within their areas into places in the diagram.
    fn settle(&mut self) {
        let inner: Vec<Rect> = self.placed.frames.clone();
        let origin = |area: Option<usize>| {
            let mut at = (0.0, 0.0);
            if let Some(area) = area {
                for end in self.input.chain(End::Area(area)) {
                    if let End::Area(a) = end
                        && let Some(rect) = inner.get(a)
                    {
                        // Its own parts start below its title.
                        let centred = self.centring(a);
                        at.0 += rect.x + PADDING + centred;
                        at.1 += rect.y + HEADING;
                    }
                }
            }
            at
        };
        let parts: Vec<(f64, f64)> = self.input.parts.iter().map(|p| origin(p.area)).collect();
        let frames: Vec<(f64, f64)> = self.input.frames.iter().map(|f| origin(f.parent)).collect();
        for (rect, (x, y)) in self.placed.parts.iter_mut().zip(parts) {
            rect.x = (rect.x + x).round();
            rect.y = (rect.y + y).round();
        }
        for (rect, (x, y)) in self.placed.frames.iter_mut().zip(frames) {
            rect.x = (rect.x + x).round();
            rect.y = (rect.y + y).round();
        }
    }

    /// An area wider than its parts, for its title, has them in the middle.
    fn centring(&self, area: usize) -> f64 {
        let Some(rect) = self.placed.frames.get(area) else {
            return 0.0;
        };
        let parts = self
            .input
            .parts
            .iter()
            .zip(&self.placed.parts)
            .filter(|(p, _)| p.area == Some(area))
            .map(|(_, r)| r.right());
        let frames = self
            .input
            .frames
            .iter()
            .zip(&self.placed.frames)
            .filter(|(f, _)| f.parent == Some(area))
            .map(|(_, r)| r.right());
        let used = parts.chain(frames).fold(0.0, f64::max);
        ((2.0_f64.mul_add(-PADDING, rect.width) - used) / 2.0).max(0.0)
    }
}

/// Lays out the whole graph afresh, its top left corner at zero.
pub(super) fn arrange(input: &Input) -> Placed {
    let mut level = Level {
        input,
        placed: Placed {
            parts: vec![Rect::new(0.0, 0.0, 0.0, 0.0); input.parts.len()],
            frames: vec![Rect::new(0.0, 0.0, 0.0, 0.0); input.frames.len()],
            rows: Vec::new(),
        },
    };
    let (width, height) = level.solve(None, input.across, 0);
    // Places within areas are needed as they are until the last one has been read.
    level.settle();
    let mut placed = level.placed;
    if input.backwards {
        for rect in placed.parts.iter_mut().chain(&mut placed.frames) {
            if input.across {
                rect.x = width - rect.right();
            } else {
                rect.y = height - rect.bottom();
            }
        }
    }
    placed
}
