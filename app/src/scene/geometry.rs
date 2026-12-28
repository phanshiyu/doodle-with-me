//! Rectangles, lines and what crosses what. Board coordinates, `y` downwards.

use crate::domain::page::Mark;

pub(crate) type Point = (f64, f64);

/// A number as the whole pixel it goes over the wire as.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is first held to a range that fits"
)]
pub(crate) const fn pixel(value: f64) -> i32 {
    if value.is_finite() {
        value.clamp(-1e6, 1e6).round() as i32
    } else {
        0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl Rect {
    pub(crate) const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub(crate) fn of(mark: &Mark) -> Self {
        let at = Self::new(
            f64::from(mark.x),
            f64::from(mark.y),
            f64::from(mark.width),
            f64::from(mark.height),
        );
        if mark.points.is_empty() {
            return at;
        }
        let path: Vec<Point> = path_of(mark);
        Self::around(&path).unwrap_or(at)
    }

    /// The smallest rectangle holding every point.
    pub(crate) fn around(points: &[Point]) -> Option<Self> {
        let (first, rest) = points.split_first()?;
        let (mut left, mut top, mut right, mut bottom) = (first.0, first.1, first.0, first.1);
        for &(x, y) in rest {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        Some(Self::new(left, top, right - left, bottom - top))
    }

    pub(crate) fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }

    pub(crate) fn right(self) -> f64 {
        self.x + self.width
    }

    pub(crate) fn bottom(self) -> f64 {
        self.y + self.height
    }

    pub(crate) const fn centre(self) -> Point {
        (
            self.width.mul_add(0.5, self.x),
            self.height.mul_add(0.5, self.y),
        )
    }

    /// Grown by `by` on every side; shrunk when it is below zero.
    pub(crate) fn grown(self, by: f64) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            by.mul_add(2.0, self.width).max(0.0),
            by.mul_add(2.0, self.height).max(0.0),
        )
    }

    /// Whether the two come closer than `margin`.
    pub(crate) fn touches(self, other: Self, margin: f64) -> bool {
        self.x < other.right() + margin
            && other.x < self.right() + margin
            && self.y < other.bottom() + margin
            && other.y < self.bottom() + margin
    }

    pub(crate) fn contains(self, other: Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.right() >= other.right()
            && self.bottom() >= other.bottom()
    }

    pub(crate) fn holds(self, (x, y): Point) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }

    /// The room the two share.
    pub(crate) fn shared(self, other: Self) -> f64 {
        let across = self.right().min(other.right()) - self.x.max(other.x);
        let down = self.bottom().min(other.bottom()) - self.y.max(other.y);
        across.max(0.0) * down.max(0.0)
    }

    /// How far a point is from the rectangle; zero inside it.
    pub(crate) fn distance(self, (x, y): Point) -> f64 {
        let across = (self.x - x).max(x - self.right()).max(0.0);
        let down = (self.y - y).max(y - self.bottom()).max(0.0);
        across.hypot(down)
    }

    /// Whether the straight line from `a` to `b` goes through the rectangle.
    pub(crate) fn crossed_by(self, a: Point, b: Point) -> bool {
        // Liang and Barsky: cut the line down to the part inside each pair of sides.
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
        for (p, q) in [
            (-dx, a.0 - self.x),
            (dx, self.right() - a.0),
            (-dy, a.1 - self.y),
            (dy, self.bottom() - a.1),
        ] {
            if p.abs() < f64::EPSILON {
                if q <= 0.0 {
                    return false;
                }
            } else if p < 0.0 {
                enter = enter.max(q / p);
            } else {
                leave = leave.min(q / p);
            }
        }
        enter < leave
    }

    /// Whether any part of the path goes through the rectangle.
    pub(crate) fn crossed(self, path: &[Point]) -> bool {
        path.windows(2)
            .any(|pair| matches!(pair, [a, b] if self.crossed_by(*a, *b)))
    }
}

/// The points of an arrow or line, where they are on the board.
pub(crate) fn path_of(mark: &Mark) -> Vec<Point> {
    mark.points
        .iter()
        .map(|[x, y]| {
            (
                f64::from(mark.x) + f64::from(*x),
                f64::from(mark.y) + f64::from(*y),
            )
        })
        .collect()
}

pub(crate) fn length(path: &[Point]) -> f64 {
    path.windows(2)
        .filter_map(|pair| match pair {
            [a, b] => Some((b.0 - a.0).hypot(b.1 - a.1)),
            _ => None,
        })
        .sum()
}

/// Whether the two straight lines cross.
pub(crate) fn cross(a: (Point, Point), b: (Point, Point)) -> bool {
    let side =
        |p: Point, q: Point, r: Point| (q.0 - p.0).mul_add(r.1 - p.1, -((q.1 - p.1) * (r.0 - p.0)));
    side(a.0, a.1, b.0) * side(a.0, a.1, b.1) < 0.0
        && side(b.0, b.1, a.0) * side(b.0, b.1, a.1) < 0.0
}
