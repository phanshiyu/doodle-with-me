//! The way an arrow or line goes: from edge to edge, round other things where it can.

use crate::scene::{Point, Rect, length};

use crate::scene::ThingKind;

/// Between an arrow's end and the edge it points at.
const GAP: f64 = 6.0;
/// How far a detour keeps from what it goes round.
const ROOM: f64 = 36.0;
/// Two arrows between the same two things run this far apart.
const APART: f64 = 22.0;

/// One end: its room and what shape it is.
#[derive(Debug, Clone, Copy)]
pub(super) struct End {
    pub(super) rect: Rect,
    pub(super) kind: ThingKind,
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
    let ends = [a.rect, b.rect]
        .iter()
        .filter(|rect| rect.grown(-4.0).crossed(path))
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

/// The way from `a` to `b`. `solid` is everything else it should not cross, and `twin` says
/// another arrow already joins the two.
pub(super) fn route(a: End, b: End, solid: &[Rect], twin: bool) -> Vec<Point> {
    let (mut from, mut to) = anchors(a.rect, b.rect);
    if twin {
        let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
        let off = (
            -(to.1 - from.1) / long * APART,
            (to.0 - from.0) / long * APART,
        );
        from = (from.0 + off.0, from.1 + off.1);
        to = (to.0 + off.0, to.1 + off.1);
    }
    let straight = clipped(a, b, from, &[], to);
    if through(&straight, a, b, solid) == 0 {
        return straight;
    }
    let score = |path: &[Point]| {
        let bends = f64::from(u32::try_from(path.len().saturating_sub(2)).unwrap_or(0));
        f64::from(through(path, a, b, solid)).mul_add(100_000.0, bends.mul_add(60.0, length(path)))
    };
    detours(a.rect, b.rect, from, to, solid)
        .iter()
        .map(|via| clipped(a, b, from, via, to))
        .chain(std::iter::once(straight.clone()))
        .min_by(|x, y| score(x).total_cmp(&score(y)))
        .unwrap_or(straight)
}
