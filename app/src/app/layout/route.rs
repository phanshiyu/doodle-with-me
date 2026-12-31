//! The way an arrow or line goes: from edge to edge, round other things where it can.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::scene::{Point, Rect, length, pixel};

use crate::scene::ThingKind;

/// Between an arrow's end and the edge it points at.
pub(super) const GAP: f64 = 6.0;
/// How far a detour keeps from what it goes round.
const ROOM: f64 = 36.0;
/// Two arrows between the same two things run this far apart.
const APART: f64 = 32.0;

/// One end: its room and what shape it is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct End {
    pub(crate) rect: Rect,
    pub(crate) kind: ThingKind,
}

/// Where the line from the middle of `end` towards `to` leaves its edge.
fn edge(end: End, from: Point, to: Point) -> Point {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let long = dx.hypot(dy);
    if long < 1.0 {
        return from;
    }
    let (half_w, half_h) = (end.rect.width / 2.0, end.rect.height / 2.0);
    let (cx, cy) = end.rect.centre();
    // How much of the way to `to` is still inside the shape.
    let inside = |t: f64| {
        let x = (dx.mul_add(t, from.0) - cx).abs() / half_w.max(1.0);
        let y = (dy.mul_add(t, from.1) - cy).abs() / half_h.max(1.0);
        match end.kind {
            ThingKind::Circle | ThingKind::Ring => x.hypot(y) <= 1.0,
            ThingKind::Diamond => x + y <= 1.0,
            _ => x <= 1.0 && y <= 1.0,
        }
    };
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for _ in 0..24 {
        let middle = f64::midpoint(low, high);
        if inside(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    let t = (high + GAP / long).min(1.0);
    (dx.mul_add(t, from.0), dy.mul_add(t, from.1))
}

/// The middles the two ends are joined from: straight across or straight down where the two
/// overlap that way.
fn anchors(a: Rect, b: Rect) -> (Point, Point) {
    let (mut from, mut to) = (a.centre(), b.centre());
    let shared = |low: f64, high: f64| (high - low > 30.0).then(|| f64::midpoint(low, high));
    if let Some(x) = shared(a.x.max(b.x), a.right().min(b.right())) {
        from.0 = x;
        to.0 = x;
    } else if let Some(y) = shared(a.y.max(b.y), a.bottom().min(b.bottom())) {
        from.1 = y;
        to.1 = y;
    }
    (from, to)
}

/// The path through `via`, cut to the edges of its ends.
fn clipped(a: End, b: End, from: Point, via: &[Point], to: Point) -> Vec<Point> {
    let first = via.first().copied().unwrap_or(to);
    let last = via.last().copied().unwrap_or(from);
    std::iter::once(edge(a, from, first))
        .chain(via.iter().copied())
        .chain(std::iter::once(edge(b, to, last)))
        .collect()
}

/// How many things the path goes through.
fn through(path: &[Point], a: End, b: End, solid: &[Rect]) -> u32 {
    let shapes = solid
        .iter()
        .filter(|rect| rect.grown(6.0).crossed(path))
        .count();
    // Doubling back into an end counts too.
    // A round or pointed end is left well inside its square, which is not doubling back.
    let inner = |end: End| {
        let by = match end.kind {
            ThingKind::Circle | ThingKind::Ring | ThingKind::Diamond => {
                end.rect.width.min(end.rect.height) * 0.3
            }
            _ => 4.0,
        };
        end.rect.grown(-by)
    };
    let ends = [a, b]
        .iter()
        .filter(|end| inner(**end).crossed(path))
        .count();
    u32::try_from(shapes.saturating_add(ends)).unwrap_or(u32::MAX)
}

/// The ways round: a bend beside the straight line, or out to a clear channel and back.
fn detours(a: Rect, b: Rect, from: Point, to: Point, solid: &[Rect]) -> Vec<Vec<Point>> {
    let mut ways = Vec::new();
    let (mx, my) = (f64::midpoint(from.0, to.0), f64::midpoint(from.1, to.1));
    let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
    let (nx, ny) = (-(to.1 - from.1) / long, (to.0 - from.0) / long);
    for off in [60.0, -60.0, 120.0, -120.0, 190.0, -190.0] {
        ways.push(vec![(nx.mul_add(off, mx), ny.mul_add(off, my))]);
    }
    // One corner, and two.
    ways.push(vec![(from.0, to.1)]);
    ways.push(vec![(to.0, from.1)]);
    ways.push(vec![(from.0, my), (to.0, my)]);
    ways.push(vec![(mx, from.1), (mx, to.1)]);
    // Outside everything that lies between the two.
    let between = a.union(b);
    let around = solid
        .iter()
        .filter(|rect| rect.touches(between, 0.0))
        .fold(between, |all, rect| all.union(*rect));
    for y in [around.y - ROOM, around.bottom() + ROOM] {
        ways.push(vec![(from.0, y), (to.0, y)]);
    }
    for x in [around.x - ROOM, around.right() + ROOM] {
        ways.push(vec![(x, from.1), (x, to.1)]);
    }
    ways
}

/// The most lines of the search grid in each direction.
const GRID: usize = 240;
/// What a corner costs the search, in pixels of length.
const TURN: i64 = 50;

/// What a way through the grid has to mind.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Minding<'a> {
    /// Never crossed.
    pub(crate) solid: &'a [Rect],
    /// Better not crossed: areas neither end is in.
    pub(crate) soft: &'a [Rect],
    /// The straight parts of arrows already there, which a new one should not run along.
    pub(crate) used: &'a [(Point, Point)],
    /// Areas the arrow has no part in, a subset of `soft`: it goes round them when it can.
    pub(crate) foreign: &'a [Rect],
}

/// The grid's lines: where a way can bend. Beside everything near the two ends.
fn lines(of: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut all: Vec<f64> = of.map(f64::round).collect();
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 4.0);
    let every = all.len().div_ceil(GRID).max(1);
    all.into_iter().step_by(every).collect()
}

/// What each step of the grid costs, level steps or upright ones. A step is along one line of the
/// grid, between two crossing ones.
struct Steps<'a> {
    along: &'a [f64],
    lines: &'a [f64],
    /// Extra length for a step, or `None` for one that crosses something solid. By line, then
    /// by place along it.
    cost: Vec<Option<i32>>,
}

impl<'a> Steps<'a> {
    fn new(along: &'a [f64], lines: &'a [f64]) -> Self {
        Self {
            along,
            lines,
            cost: vec![Some(0); along.len().saturating_mul(lines.len())],
        }
    }

    /// Calls `mark` for every step that meets the band from `low` to `high` on the lines between
    /// `from` and `to`, with the length they share.
    fn each(
        &mut self,
        (low, high): (f64, f64),
        (from, to): (f64, f64),
        mark: impl Fn(&mut Option<i32>, f64),
    ) {
        let first_line = self.lines.partition_point(|&l| l <= from);
        let first_step = self.along.partition_point(|&a| a <= low).saturating_sub(1);
        for (line, _) in self
            .lines
            .iter()
            .enumerate()
            .skip(first_line)
            .take_while(|(_, l)| **l < to)
        {
            for step in first_step..self.along.len().saturating_sub(1) {
                let (Some(&a), Some(&b)) =
                    (self.along.get(step), self.along.get(step.saturating_add(1)))
                else {
                    break;
                };
                if a >= high {
                    break;
                }
                let shared = b.min(high) - a.max(low);
                if shared > 0.0
                    && let Some(cost) = self
                        .cost
                        .get_mut(line.saturating_mul(self.along.len()).saturating_add(step))
                {
                    mark(cost, shared);
                }
            }
        }
    }

    fn get(&self, line: usize, step: usize) -> Option<i32> {
        self.cost
            .get(line.saturating_mul(self.along.len()).saturating_add(step))
            .copied()
            .flatten()
    }
}

const fn add(cost: &mut Option<i32>, more: f64) {
    if let Some(cost) = cost {
        *cost = cost.saturating_add(pixel(more));
    }
}

/// The cheapest way of level and upright parts from `from` to `to` that crosses nothing solid.
/// `None` when there is none.
fn search(ends: (Rect, Rect), from: Point, to: Point, minding: Minding<'_>) -> Option<Vec<Point>> {
    let region = ends.0.union(ends.1).grown(500.0);
    let near: Vec<Rect> = minding
        .solid
        .iter()
        .filter(|r| r.touches(region, 0.0))
        .map(|r| r.grown(9.0))
        .collect();
    let soft: Vec<Rect> = minding
        .soft
        .iter()
        .filter(|r| r.touches(region, 0.0))
        .copied()
        .collect();
    let around = [ends.0.grown(28.0), ends.1.grown(28.0)];
    let beside = near.iter().chain(&soft).chain(&around);
    let xs = lines(
        beside
            .clone()
            .flat_map(|r| [r.x - 12.0, r.right() + 12.0])
            .chain([from.0, to.0]),
    );
    let ys = lines(
        beside
            .flat_map(|r| [r.y - 12.0, r.bottom() + 12.0])
            .chain([from.1, to.1]),
    );
    let mut level = Steps::new(&xs, &ys);
    let mut upright = Steps::new(&ys, &xs);
    price(&mut level, &mut upright, (&near, &soft), minding.used);
    walk(&level, &upright, from, to)
}

/// Marks what each step of the grid costs, or that it can't be taken.
fn price(
    level: &mut Steps<'_>,
    upright: &mut Steps<'_>,
    (near, soft): (&[Rect], &[Rect]),
    used: &[(Point, Point)],
) {
    for r in near {
        let (across, down) = ((r.x, r.right()), (r.y, r.bottom()));
        level.each(across, down, |cost, _| *cost = None);
        upright.each(down, across, |cost, _| *cost = None);
    }
    for r in soft {
        let (across, down) = ((r.x, r.right()), (r.y, r.bottom()));
        // Going round is worth up to half as much again: through costs four times the length.
        let dear = |cost: &mut Option<i32>, shared: f64| add(cost, shared * 3.0);
        level.each(across, down, dear);
        upright.each(down, across, dear);
    }
    // Running along an arrow that is there makes the two hard to tell apart.
    for &(a, b) in used {
        let twice = |cost: &mut Option<i32>, shared: f64| add(cost, shared * 2.0);
        if (a.1 - b.1).abs() < 1.0 {
            level.each(
                (a.0.min(b.0), a.0.max(b.0)),
                (a.1 - 30.0, a.1 + 30.0),
                twice,
            );
        } else if (a.0 - b.0).abs() < 1.0 {
            upright.each(
                (a.1.min(b.1), a.1.max(b.1)),
                (a.0 - 30.0, a.0 + 30.0),
                twice,
            );
        }
    }
}

/// The walk over the priced grid.
fn walk(level: &Steps<'_>, upright: &Steps<'_>, from: Point, to: Point) -> Option<Vec<Point>> {
    let (xs, ys) = (level.along, upright.along);
    let nearest = |of: &[f64], value: f64| {
        of.iter()
            .enumerate()
            .min_by(|a, b| (a.1 - value).abs().total_cmp(&(b.1 - value).abs()))
            .map(|(i, _)| i)
    };
    let start = (nearest(xs, from.0)?, nearest(ys, from.1)?);
    let goal = (nearest(xs, to.0)?, nearest(ys, to.1)?);
    let (wide, tall) = (xs.len(), ys.len());
    let cells = wide.saturating_mul(tall).saturating_mul(3);
    let index = |(x, y): (usize, usize), way: usize| {
        y.saturating_mul(wide)
            .saturating_add(x)
            .saturating_mul(3)
            .saturating_add(way)
    };
    let point = |(x, y): (usize, usize)| Some((*xs.get(x)?, *ys.get(y)?));
    let guess = |cell: (usize, usize)| {
        point(cell).map_or(0, |p| {
            i64::from(pixel((p.0 - to.0).abs() + (p.1 - to.1).abs()))
        })
    };
    let mut best = vec![i64::MAX; cells];
    let mut back = vec![usize::MAX; cells];
    let mut open = BinaryHeap::new();
    *best.get_mut(index(start, 0))? = 0;
    open.push(Reverse((guess(start), 0_i64, start, 0_usize)));
    while let Some(Reverse((_, cost, cell, way))) = open.pop() {
        if cell == goal {
            let mut path = Vec::new();
            let mut at = index(cell, way);
            while at != usize::MAX {
                let spot = at.checked_div(3)?;
                path.push(point((spot.checked_rem(wide)?, spot.checked_div(wide)?))?);
                at = *back.get(at)?;
            }
            path.reverse();
            return Some(path);
        }
        if cost > *best.get(index(cell, way))? {
            continue;
        }
        let (x, y) = cell;
        let steps = [
            (
                x.checked_add(1).filter(|x| *x < wide).map(|n| (n, y)),
                1,
                level.get(y, x),
            ),
            (
                x.checked_sub(1).map(|n| (n, y)),
                1,
                x.checked_sub(1).and_then(|n| level.get(y, n)),
            ),
            (
                y.checked_add(1).filter(|y| *y < tall).map(|n| (x, n)),
                2,
                upright.get(x, y),
            ),
            (
                y.checked_sub(1).map(|n| (x, n)),
                2,
                y.checked_sub(1).and_then(|n| upright.get(x, n)),
            ),
        ];
        for (next, turned, extra) in steps {
            let (Some(next), Some(extra)) = (next, extra) else {
                continue;
            };
            let (a, b) = (point(cell)?, point(next)?);
            let mut step = i64::from(pixel((b.0 - a.0).abs() + (b.1 - a.1).abs()))
                .saturating_add(i64::from(extra));
            if way != 0 && way != turned {
                step = step.saturating_add(TURN);
            }
            let total = cost.saturating_add(step);
            let there = index(next, turned);
            if total < *best.get(there)? {
                *best.get_mut(there)? = total;
                *back.get_mut(there)? = index(cell, way);
                open.push(Reverse((
                    total.saturating_add(guess(next)),
                    total,
                    next,
                    turned,
                )));
            }
        }
    }
    None
}

/// The searched way, starting at the edge of the first end and stopping at the edge of the last,
/// with every part of it as level or upright as it was found.
fn trimmed(a: End, b: End, way: &[Point]) -> Vec<Point> {
    let cut = |end: End, way: &[Point]| -> Vec<Point> {
        let inside = way
            .iter()
            .take_while(|p| end.rect.grown(1.0).holds(**p))
            .count()
            .max(1);
        let mut kept: Vec<Point> = way.iter().skip(inside).copied().collect();
        if let (Some(&last), Some(&first)) = (way.get(inside.saturating_sub(1)), kept.first()) {
            kept.insert(0, edge(end, last, first));
        }
        kept
    };
    let mut kept = cut(a, way);
    kept.reverse();
    let mut kept = cut(b, &kept);
    kept.reverse();
    kept
}

/// How much of the straight part from `a` to `b` runs along one already there.
fn along_used((a, b): (Point, Point), used: &[(Point, Point)]) -> f64 {
    let flat = (a.1 - b.1).abs() < 1.0;
    // The same, seen from the side the part runs along.
    let turned = |p: Point| if flat { p } else { (p.1, p.0) };
    let (a, b) = (turned(a), turned(b));
    used.iter()
        .map(|&(c, d)| {
            let (c, d) = (turned(c), turned(d));
            if (c.1 - a.1).abs() < 30.0 && (d.1 - a.1).abs() < 30.0 {
                (a.0.max(b.0).min(c.0.max(d.0)) - a.0.min(b.0).max(c.0.min(d.0))).max(0.0)
            } else {
                0.0
            }
        })
        .sum()
}

/// Drops the points that are on the straight line between their neighbours.
pub(crate) fn straighten(path: &[Point]) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::new();
    for &p in path {
        if kept
            .last()
            .is_some_and(|l| (l.0 - p.0).hypot(l.1 - p.1) < 1.0)
        {
            continue;
        }
        if let [.., a, b] = kept.as_slice() {
            let cross = (b.0 - a.0).mul_add(p.1 - a.1, -((b.1 - a.1) * (p.0 - a.0)));
            if cross.abs() < 1.0 {
                kept.pop();
            }
        }
        kept.push(p);
    }
    kept
}

/// The way from `a` to `b` through the points asked for, one straight part to the next.
pub(crate) fn via(a: End, b: End, through: &[Point]) -> Vec<Point> {
    clipped(a, b, a.rect.centre(), through, b.rect.centre())
}

/// The way from `a` to `b`. `solid` is everything else it should not cross, and `twin` says
/// another arrow already joins the two.
pub(crate) fn route(a: End, b: End, solid: &[Rect], twin: bool) -> Vec<Point> {
    let minding = Minding {
        solid,
        soft: &[],
        used: &[],
        foreign: &[],
    };
    route_minding(a, b, minding, twin)
}

/// As `route`, minding areas and the arrows already there.
pub(crate) fn route_minding(a: End, b: End, minding: Minding<'_>, twin: bool) -> Vec<Point> {
    let solid = minding.solid;
    let (mut from, mut to) = anchors(a.rect, b.rect);
    if twin {
        let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
        let off = (
            -(to.1 - from.1) / long * APART,
            (to.0 - from.0) / long * APART,
        );
        // Still within the ends, so that the arrow touches them.
        let within = |p: Point, r: Rect| {
            let r = r.grown(-r.width.min(r.height).min(16.0) / 4.0);
            (p.0.clamp(r.x, r.right()), p.1.clamp(r.y, r.bottom()))
        };
        from = within((from.0 + off.0, from.1 + off.1), a.rect);
        to = within((to.0 + off.0, to.1 + off.1), b.rect);
    }
    let straight = clipped(a, b, from, &[], to);
    let soft = |path: &[Point]| minding.soft.iter().any(|r| r.crossed(path));
    // How far it runs along arrows that are there, where the two can't be told apart.
    let shared = |path: &[Point]| {
        path.windows(2)
            .filter_map(|w| match w {
                [a, b] => Some(along_used((*a, *b), minding.used)),
                _ => None,
            })
            .sum::<f64>()
    };
    if through(&straight, a, b, solid) == 0 && !soft(&straight) && shared(&straight) < 40.0 {
        return straight;
    }
    let score = |path: &[Point]| {
        let bends = f64::from(u32::try_from(path.len().saturating_sub(2)).unwrap_or(0));
        let cost = bends.mul_add(60.0, shared(path).mul_add(3.0, length(path)));
        f64::from(through(path, a, b, solid)).mul_add(100_000.0, cost)
    };
    let detour = detours(a.rect, b.rect, from, to, solid)
        .iter()
        .map(|via| clipped(a, b, from, via, to))
        .chain(std::iter::once(straight.clone()))
        .min_by(|x, y| score(x).total_cmp(&score(y)))
        .unwrap_or_else(|| straight.clone());
    if through(&detour, a, b, solid) == 0 && !soft(&detour) && shared(&detour) < 40.0 {
        return detour;
    }
    let Some(found) = search((a.rect, b.rect), from, to, minding) else {
        return detour;
    };
    let path = trimmed(a, b, &straighten(&found));
    if path.len() >= 2 && through(&path, a, b, solid) <= through(&detour, a, b, solid) {
        path
    } else {
        detour
    }
}

/// A side of a thing that an arrow leaves or enters by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Face {
    Left,
    Right,
    Top,
    Bottom,
}

impl Face {
    const fn out(self) -> Point {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::Top => (0.0, -1.0),
            Self::Bottom => (0.0, 1.0),
        }
    }

    const fn sideways(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// The sides an arrow from `a` to `b` leaves and enters by: those that face each other, along the
/// way the diagram reads where there is room.
pub(crate) fn faces(a: Rect, b: Rect, across: bool) -> (Face, Face) {
    let beside = if b.x >= a.right() + 10.0 {
        Some((Face::Right, Face::Left))
    } else if a.x >= b.right() + 10.0 {
        Some((Face::Left, Face::Right))
    } else {
        None
    };
    let stacked = if b.y >= a.bottom() + 10.0 {
        Some((Face::Bottom, Face::Top))
    } else if a.y >= b.bottom() + 10.0 {
        Some((Face::Top, Face::Bottom))
    } else {
        None
    };
    let (first, second) = if across {
        (beside, stacked)
    } else {
        (stacked, beside)
    };
    first.or(second).unwrap_or((Face::Right, Face::Left))
}

/// The `slot`th of `of` places along a side, just clear of it. One is in the middle.
pub(crate) fn port(rect: Rect, face: Face, slot: usize, of: usize) -> Point {
    let (cx, cy) = rect.centre();
    let length = if face.sideways() {
        rect.height
    } else {
        rect.width
    };
    let number = |n: usize| f64::from(u32::try_from(n).unwrap_or(0));
    let apart = ((length - 12.0) / (number(of) - 1.0).max(1.0)).clamp(0.0, 60.0);
    let off = (number(slot) - (number(of) - 1.0) / 2.0) * apart;
    match face {
        Face::Left => (rect.x - GAP, cy + off),
        Face::Right => (rect.right() + GAP, cy + off),
        Face::Top => (cx + off, rect.y - GAP),
        Face::Bottom => (cx + off, rect.bottom() + GAP),
    }
}

/// Lanes of a gap 32 px and 64 px either side of its middle: where arrows that share the gap go
/// when the middle is taken.
fn spread(first: f64, last: f64) -> impl Iterator<Item = f64> {
    let (low, high) = (first.min(last), first.max(last));
    [32.0, -32.0, 64.0, -64.0]
        .into_iter()
        .map(move |off| f64::midpoint(first, last) + off)
        .filter(move |lane| *lane > low + 8.0 && *lane < high - 8.0)
}

/// What a way of level and upright parts costs: corners, going through what is better not gone
/// through, running along arrows that are there, crossing them, and length.
fn lane_cost(path: &[Point], minding: Minding<'_>) -> f64 {
    let bends = f64::from(u32::try_from(path.len().saturating_sub(2)).unwrap_or(0));
    let parts = || {
        path.windows(2).filter_map(|w| match w {
            [a, b] => Some((*a, *b)),
            _ => None,
        })
    };
    let soft: f64 = parts()
        .filter(|(a, b)| minding.soft.iter().any(|r| r.crossed_by(*a, *b)))
        .map(|(a, b)| (b.0 - a.0).abs() + (b.1 - a.1).abs())
        .sum();
    let shared: f64 = parts().map(|p| along_used(p, minding.used)).sum();
    // Another way round is worth a good deal if it crosses fewer arrows.
    let crossed: f64 = parts().map(|(a, b)| crosses(a, b, minding.used)).sum();
    bends.mul_add(
        60.0,
        soft.mul_add(
            6.0,
            shared.mul_add(2.0, crossed.mul_add(90.0, length(path))),
        ),
    )
}

/// A way of level and upright parts from one port to another. `minding.solid` holds the ends
/// themselves too, so that it goes round them.
pub(crate) fn lanes(
    (a, b): (Rect, Rect),
    (from, leaving): (Point, Face),
    (to, entering): (Point, Face),
    minding: Minding<'_>,
) -> Option<Vec<Point>> {
    let stub = |p: Point, face: Face| {
        let (x, y) = face.out();
        (x.mul_add(16.0, p.0), y.mul_add(16.0, p.1))
    };
    let (first, last) = (stub(from, leaving), stub(to, entering));
    let mut ways: Vec<Vec<Point>> = Vec::new();
    let level = (from.1 - to.1).abs() < 1.0 || (from.0 - to.0).abs() < 1.0;
    if level {
        ways.push(vec![from, to]);
    }
    let share = [0.5, 0.25, 0.75];
    if leaving.sideways() && entering.sideways() {
        let lanes = share
            .iter()
            .map(|s| (last.0 - first.0).mul_add(*s, first.0));
        for x in lanes
            .chain(spread(first.0, last.0))
            .chain([first.0, last.0])
        {
            ways.push(vec![from, (x, from.1), (x, to.1), to]);
        }
    } else if !leaving.sideways() && !entering.sideways() {
        let lanes = share
            .iter()
            .map(|s| (last.1 - first.1).mul_add(*s, first.1));
        for y in lanes
            .chain(spread(first.1, last.1))
            .chain([first.1, last.1])
        {
            ways.push(vec![from, (from.0, y), (to.0, y), to]);
        }
    } else if leaving.sideways() {
        ways.push(vec![from, (to.0, from.1), to]);
    } else {
        ways.push(vec![from, (from.0, to.1), to]);
    }
    // Not even along the edge of anything else: an arrow there looks like part of its outline.
    // 24 px from it where that can be had, else as near as 8.
    let clear = |path: &[Point], room: f64| {
        !minding.solid.iter().any(|&r| {
            let own = r == a || r == b;
            r.grown(if own { -1.0 } else { room }).crossed(path)
        })
    };
    // The first and last parts must go the way their side faces.
    let faces_right = |path: &[Point]| {
        let heads = |a: Option<&Point>, b: Option<&Point>, face: Face| {
            a.zip(b).is_some_and(|(a, b)| {
                let (x, y) = face.out();
                (b.0 - a.0).mul_add(x, (b.1 - a.1) * y) >= -0.5
            })
        };
        heads(path.first(), path.get(1), leaving)
            && heads(path.last(), path.iter().rev().nth(1), entering)
    };
    let cost = |path: &[Point]| lane_cost(path, minding);
    let pick = |room: f64| {
        ways.iter()
            .map(|way| straighten(way))
            .filter(|way| clear(way, room) && faces_right(way))
            .min_by(|x, y| cost(x).total_cmp(&cost(y)))
    };
    let searched = |room: f64| {
        let mut way = vec![from];
        way.extend(search((a, b), first, last, minding)?);
        way.push(to);
        Some(straighten(&way)).filter(|way| clear(way, room))
    };
    // One that goes through an area it has no part in is not taken without a look for another.
    for room in [KEEP_OFF, 8.0] {
        match pick(room) {
            Some(best) if !crosses_foreign(&best, minding.foreign) => return Some(best),
            Some(best) => {
                return Some(
                    searched(room)
                        .filter(|other| cost(other) < cost(&best))
                        .unwrap_or(best),
                );
            }
            None => {
                if let Some(found) = searched(room) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// The room an arrow keeps from a thing it doesn't join, where that can be had.
const KEEP_OFF: f64 = 24.0;

/// Whether a way goes through any of these areas.
fn crosses_foreign(path: &[Point], foreign: &[Rect]) -> bool {
    foreign.iter().any(|r| r.grown(-3.0).crossed(path))
}

/// How many of the level or upright arrows that are there the stretch from `a` to `b` crosses.
fn crosses(a: Point, b: Point, used: &[(Point, Point)]) -> f64 {
    let level = (a.1 - b.1).abs() < 1.0;
    let turned = |p: Point| if level { p } else { (p.1, p.0) };
    let (a, b) = (turned(a), turned(b));
    let found = used
        .iter()
        .filter(|&&(c, d)| {
            let (c, d) = (turned(c), turned(d));
            (c.0 - d.0).abs() < 1.0
                && c.0 > a.0.min(b.0) + 1.0
                && c.0 < a.0.max(b.0) - 1.0
                && a.1 > c.1.min(d.1) + 1.0
                && a.1 < c.1.max(d.1) - 1.0
        })
        .count();
    f64::from(u32::try_from(found).unwrap_or(0))
}

/// A square cornered way from one thing to another, by the sides that face each other. `None`
/// when there is none.
pub(crate) fn square(a: Rect, b: Rect, solid: &[Rect]) -> Option<Vec<Point>> {
    let ((ax, ay), (bx, by)) = (a.centre(), b.centre());
    let (leaving, entering) = faces(a, b, (bx - ax).abs() >= (by - ay).abs());
    let mut all = solid.to_vec();
    all.extend([a, b]);
    let minding = Minding {
        solid: &all,
        soft: &[],
        used: &[],
        foreign: &[],
    };
    lanes(
        (a, b),
        (port(a, leaving, 0, 1), leaving),
        (port(b, entering, 0, 1), entering),
        minding,
    )
}

/// Upright and level stretches that lie on each other are set side by side.
pub(crate) fn side_by_side(ways: &mut [Vec<Point>]) {
    for upright in [true, false] {
        let turned = |p: Point| if upright { p } else { (p.1, p.0) };
        // Each stretch between two corners: where it is, how far it reaches, and whose.
        let mut found: Vec<(f64, f64, f64, usize, usize)> = Vec::new();
        for (w, way) in ways.iter().enumerate() {
            for (i, pair) in way.windows(2).enumerate() {
                let [a, b] = pair else { continue };
                let (a, b) = (turned(*a), turned(*b));
                let inner = i > 0 && i.saturating_add(2) < way.len();
                if inner && (a.0 - b.0).abs() < 1.0 {
                    found.push((a.0, a.1.min(b.1), a.1.max(b.1), w, i));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut done = vec![false; found.len()];
        for i in 0..found.len() {
            if done.get(i) != Some(&false) {
                continue;
            }
            let Some(&(at, mut low, mut high, _, _)) = found.get(i) else {
                continue;
            };
            let mut together = vec![i];
            for (j, other) in found.iter().enumerate().skip(i.saturating_add(1)) {
                if done.get(j) == Some(&false)
                    && (other.0 - at).abs() < 31.0
                    && other.1 < high
                    && low < other.2
                {
                    together.push(j);
                    low = low.min(other.1);
                    high = high.max(other.2);
                }
            }
            let n = f64::from(u32::try_from(together.len()).unwrap_or(1));
            for (k, &j) in together.iter().enumerate() {
                if let Some(flag) = done.get_mut(j) {
                    *flag = true;
                }
                if together.len() < 2 {
                    continue;
                }
                let new =
                    (f64::from(u32::try_from(k).unwrap_or(0)) - (n - 1.0) / 2.0).mul_add(32.0, at);
                let Some(&(_, _, _, w, seg)) = found.get(j) else {
                    continue;
                };
                for end in [seg, seg.saturating_add(1)] {
                    if let Some(point) = ways.get_mut(w).and_then(|way| way.get_mut(end)) {
                        if upright {
                            point.0 = new;
                        } else {
                            point.1 = new;
                        }
                    }
                }
            }
        }
    }
}
