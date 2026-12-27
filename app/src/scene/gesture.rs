//! What a person's freehand strokes most likely mean, by simple geometry. When in doubt it is just
//! a drawing.

use std::f64::consts::{PI, TAU};

use super::{Point, Rect, cross, length};

/// One thing the person drew by hand: one stroke, or a few that belong together.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Gesture {
    pub(super) meaning: Meaning,
    pub(super) rect: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Meaning {
    /// A loop around something.
    Circle,
    Arrow {
        from: Point,
        to: Point,
    },
    Line {
        from: Point,
        to: Point,
    },
    Cross,
    /// Anything else, handwriting included.
    Drawing,
}

/// A loop goes round at least this far.
const MOST_OF_A_TURN: f64 = 4.7;
/// How far from an oval a loop may stray and still be a circle. A rectangle's corners are
/// further out than this.
const OFF_ROUND: f64 = 0.3;
/// How far a hand misses the same spot by.
const SHAKE: f64 = 9.0;
/// A line this short inside a sketch belongs to it.
const PART_OF_A_SKETCH: f64 = 150.0;
/// Strokes nearer than this belong to the same writing.
const NEAR: f64 = 36.0;

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// How far a path turns around the middle of its bounds.
fn turning(path: &[Point], middle: Point) -> f64 {
    let angle = |p: Point| (p.1 - middle.1).atan2(p.0 - middle.0);
    let total: f64 = path
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] => {
                let turned = angle(*b) - angle(*a);
                Some((turned + PI).rem_euclid(TAU) - PI)
            }
            _ => None,
        })
        .sum();
    total.abs()
}

/// Whether every point lies near the oval that fills the bounds.
fn oval(path: &[Point], rect: Rect) -> bool {
    let (cx, cy) = rect.centre();
    let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
    path.iter()
        .all(|(x, y)| (((x - cx) / rx).hypot((y - cy) / ry) - 1.0).abs() < OFF_ROUND)
}

/// The path without the points a shaking hand adds, which would make it much longer than it is.
fn steadied(path: &[Point]) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::new();
    for &point in path {
        if kept
            .last()
            .is_none_or(|last| distance(*last, point) >= SHAKE)
        {
            kept.push(point);
        }
    }
    // Where it ends matters, however near the point before.
    if let (Some(&end), true) = (path.last(), kept.last() != path.last()) {
        kept.push(end);
    }
    kept
}

fn single(drawn: &[Point]) -> Option<Gesture> {
    let rect = Rect::around(drawn)?;
    let path = &steadied(drawn);
    let across = rect.width.hypot(rect.height);
    let long = length(path);
    let (&start, &end) = (path.first()?, path.last()?);
    let drawing = Gesture {
        meaning: Meaning::Drawing,
        rect,
    };
    if across < 40.0 {
        return Some(drawing);
    }
    let round = rect.width.min(rect.height) > 30.0;
    if round
        && distance(start, end) < across * 0.45
        && long > across * 2.0
        && turning(path, rect.centre()) > MOST_OF_A_TURN
        && oval(path, rect)
    {
        return Some(Gesture {
            meaning: Meaning::Circle,
            rect,
        });
    }
    // Straight up to the farthest point; a little more after it is a head drawn in one go.
    // The first time it gets as far as it goes, give or take a shake: a head drawn by going back
    // to the tip gets there again.
    let farthest = path.iter().map(|p| distance(start, *p)).fold(0.0, f64::max);
    let (far_at, &far) = path
        .iter()
        .enumerate()
        .find(|(_, p)| distance(start, **p) >= farthest - SHAKE)?;
    let shaft = length(path.get(..=far_at)?);
    let tail = long - shaft;
    if distance(start, far) < 60.0 || distance(start, far) < shaft * 0.88 || tail > shaft * 0.6 {
        return Some(drawing);
    }
    let meaning = if tail > 14.0 {
        Meaning::Arrow {
            from: start,
            to: far,
        }
    } else {
        Meaning::Line {
            from: start,
            to: far,
        }
    };
    Some(Gesture { meaning, rect })
}

/// Whether the two lines cross within the middle half of each.
fn middling(a: (Point, Point), b: (Point, Point)) -> bool {
    let along = |p: (Point, Point), q: (Point, Point)| {
        let (dx, dy) = (p.1.0 - p.0.0, p.1.1 - p.0.1);
        let (ex, ey) = (q.1.0 - q.0.0, q.1.1 - q.0.1);
        let below = dx.mul_add(ey, -(dy * ex));
        if below.abs() < f64::EPSILON {
            return 0.0;
        }
        (q.0.0 - p.0.0).mul_add(ey, -((q.0.1 - p.0.1) * ex)) / below
    };
    [along(a, b), along(b, a)]
        .iter()
        .all(|at| (0.25..=0.75).contains(at))
}

/// The two ends of a gesture that is a straight line.
const fn line(gesture: &Gesture) -> Option<(Point, Point)> {
    match gesture.meaning {
        Meaning::Line { from, to } => Some((from, to)),
        _ => None,
    }
}

/// Whether a short stroke is the head of the line: it sits on one of its ends.
fn head_of(short: &Gesture, path: &[Point], end: Point) -> bool {
    let long = short.rect.width.hypot(short.rect.height);
    long < 90.0 && path.iter().any(|p| distance(*p, end) < 24.0)
}

/// Makes a line and the head drawn beside it into an arrow, and two lines that cross into a cross.
fn joined(mut found: Vec<(Gesture, Vec<Point>)>) -> Vec<(Gesture, Vec<Point>)> {
    let mut at = 0;
    while at < found.len() {
        let Some((from, to)) = found.get(at).and_then(|(g, _)| line(g)) else {
            at = at.saturating_add(1);
            continue;
        };
        let crossing = found.iter().enumerate().find_map(|(other, (gesture, _))| {
            let (a, b) = line(gesture)?;
            // Two long ways that happen to cross are two lines; a cross is crossed near the middle.
            (other != at && cross((from, to), (a, b)) && middling((from, to), (a, b)))
                .then_some(other)
        });
        if let Some(other) = crossing {
            let (second, _) = found.remove(other);
            at = at.saturating_sub(usize::from(other < at));
            if let Some((first, _)) = found.get_mut(at) {
                first.rect = first.rect.union(second.rect);
                first.meaning = Meaning::Cross;
            }
            continue;
        }
        let head = found
            .iter()
            .enumerate()
            .find_map(|(other, (gesture, path))| {
                if other == at
                    || gesture.rect.width.hypot(gesture.rect.height) > distance(from, to) * 0.6
                {
                    return None;
                }
                if head_of(gesture, path, to) {
                    Some((other, from, to))
                } else if head_of(gesture, path, from) {
                    Some((other, to, from))
                } else {
                    None
                }
            });
        if let Some((other, tail, tip)) = head {
            let (second, _) = found.remove(other);
            at = at.saturating_sub(usize::from(other < at));
            if let Some((first, _)) = found.get_mut(at) {
                first.rect = first.rect.union(second.rect);
                first.meaning = Meaning::Arrow {
                    from: tail,
                    to: tip,
                };
            }
            // A second half of the head, drawn on its own.
            let (mut index, mut earlier) = (0_usize, 0_usize);
            found.retain(|(g, p)| {
                let half = index != at && g.meaning == Meaning::Drawing && head_of(g, p, tip);
                earlier = earlier.saturating_add(usize::from(half && index < at));
                index = index.saturating_add(1);
                !half
            });
            at = at.saturating_sub(earlier);
        }
        at = at.saturating_add(1);
    }
    found
}

/// What these freehand strokes mean.
pub(super) fn read(strokes: &[Vec<Point>]) -> Vec<Gesture> {
    let found = strokes
        .iter()
        .filter_map(|path| Some((single(path)?, path.clone())))
        .collect();
    let mut gestures: Vec<Gesture> = Vec::new();
    for (mut gesture, _) in joined(found) {
        // Small scribbles close together are one piece of writing, and may bridge two.
        while gesture.meaning == Meaning::Drawing {
            let near = gestures.iter().position(|other| {
                other.meaning == Meaning::Drawing && other.rect.touches(gesture.rect, NEAR)
            });
            let Some(near) = near else { break };
            gesture.rect = gesture.rect.union(gestures.remove(near).rect);
        }
        gestures.push(gesture);
    }
    within(gestures)
}

/// A scribble or a short line inside a sketch is part of the sketch. An arrow, a cross, a loop or
/// a long line says something of its own.
fn within(gestures: Vec<Gesture>) -> Vec<Gesture> {
    let sketches: Vec<Rect> = gestures
        .iter()
        .filter(|g| g.meaning == Meaning::Drawing)
        .map(|g| g.rect)
        .collect();
    gestures
        .into_iter()
        .filter(|g| {
            let part = match g.meaning {
                Meaning::Drawing => true,
                Meaning::Line { from, to } => distance(from, to) < PART_OF_A_SKETCH,
                _ => false,
            };
            !part
                || !sketches
                    .iter()
                    .any(|sketch| *sketch != g.rect && sketch.grown(4.0).contains(g.rect))
        })
        .collect()
}
