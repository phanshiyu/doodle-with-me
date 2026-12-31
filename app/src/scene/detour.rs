//! Whether an arrow that crosses an area it has no part in could go round it without much more
//! length. A pure check of geometry.

use super::geometry::length;
use super::{Point, Rect};

/// A way round an area is taken when it is at most this much longer.
pub(crate) const AROUND_AT_MOST: f64 = 1.5;
/// How far outside an area a way round keeps.
const ROUND_ROOM: f64 = 16.0;

/// How far along the way round a rectangle, grown by `ROUND_ROOM`, the walk from one point to the
/// other is, the shorter of the two ways.
fn walk_round(area: Rect, from: Point, to: Point) -> f64 {
    let ring = area.grown(ROUND_ROOM);
    let (w, h) = (ring.width, ring.height);
    // The distance along the ring, clockwise from its top left corner, of the nearest point.
    let place = |(x, y): Point| {
        let (cx, cy) = (
            x.clamp(ring.x, ring.right()),
            y.clamp(ring.y, ring.bottom()),
        );
        let to_sides = [
            (cy - ring.y, 0),
            (ring.right() - cx, 1),
            (ring.bottom() - cy, 2),
            (cx - ring.x, 3),
        ];
        let near = to_sides
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(0, |s| s.1);
        match near {
            0 => cx - ring.x,
            1 => w + (cy - ring.y),
            2 => w + h + (ring.right() - cx),
            _ => w.mul_add(2.0, h) + (ring.bottom() - cy),
        }
    };
    let whole = (w + h) * 2.0;
    let apart = (place(from) - place(to)).abs();
    let walked = apart.min(whole - apart);
    // To the ring and back from it.
    walked + ring.distance(from).max(ROUND_ROOM) + ring.distance(to).max(ROUND_ROOM)
}

/// Whether a way round an area that an arrow crosses would be at most half as long again.
pub(crate) fn way_round(path: &[Point], area: Rect) -> bool {
    let inner = area.grown(-3.0);
    let total = length(path);
    let mut inside: Vec<usize> = Vec::new();
    for (i, w) in path.windows(2).enumerate() {
        if let [a, b] = w
            && inner.crossed_by(*a, *b)
        {
            inside.push(i);
        }
    }
    let (Some(&first), Some(&last)) = (inside.first(), inside.last()) else {
        return false;
    };
    let (Some(&start), Some(&end)) = (path.get(first), path.get(last.saturating_add(1))) else {
        return false;
    };
    let between = length(path.get(first..=last.saturating_add(1)).unwrap_or_default());
    let new = total - between + walk_round(area, start, end);
    new <= total * AROUND_AT_MOST
}
