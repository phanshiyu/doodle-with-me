//! What every flowchart, state diagram and tables plan keeps to, and the check of a finished one
//! against it. The same check decides whether a layout is laid out again, and what the tests
//! count.

use std::collections::BTreeMap;

use crate::scene::{Point, Rect, length, path_of};

use super::geometry::{FONT, room};
use super::nodes::words_at;
use super::{Piece, TITLE_KEY, is_area};

/// Two arrows never run side by side closer than this.
pub(super) const APART: f64 = 14.0;
/// Except for a stretch shorter than this, as where both arrive at one shape.
pub(super) const ALONGSIDE: f64 = 20.0;
/// The least room between two shapes.
pub(super) const SHAPE_GAP: f64 = 40.0;
/// The least room between an arrow and a shape it doesn't join.
pub(super) const CLEAR: f64 = 14.0;
/// The least room round the words of an arrow.
pub(super) const AIR: f64 = 2.0;
/// The least of an arrow seen before its words, past any stack at its start.
pub(super) const LINE_BEFORE: f64 = 14.0;
/// The least of it seen after them, where the head is.
pub(super) const LINE_HEAD: f64 = 22.0;
/// The least angle, in degrees, at which two arrows cross.
pub(super) const CROSSING: f64 = 30.0;
/// No two arrows cross this near a corner of either.
pub(super) const CORNER: f64 = 8.0;
/// How far the copies of a stack reach past it.
pub(super) const STACK: f64 = 16.0;

/// Where the number of a stack is written.
pub(super) fn count_at(part: Rect) -> Rect {
    Rect::new(part.right() - 8.0, part.y - 41.0, 56.0, 28.0)
}

/// The thin strips along the four edges of an area.
pub(super) fn borders(area: Rect) -> [Rect; 4] {
    [
        Rect::new(area.x, area.y - 3.0, area.width, 6.0),
        Rect::new(area.x, area.bottom() - 3.0, area.width, 6.0),
        Rect::new(area.x - 3.0, area.y, 6.0, area.height),
        Rect::new(area.right() - 3.0, area.y, 6.0, area.height),
    ]
}

/// Where the name of an area is written: in the middle of its top.
pub(super) fn name_at(area: Rect, label: &str) -> Rect {
    let (width, height) = room(label, FONT);
    Rect::new(
        area.x + (area.width - width) / 2.0,
        area.y + 4.0,
        width,
        height,
    )
}

/// A promise broken, and by what, in the diagram's own names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Broken {
    /// `shapes`, `through`, `words`, `beside`, `line` or `crossing`.
    pub(crate) rule: &'static str,
    pub(crate) what: String,
    /// The keys of what the arrow that broke it joins, when an arrow did.
    pub(super) ends: Option<[String; 2]>,
}

struct Shape<'a> {
    piece: &'a Piece,
    /// With the copies of its stack.
    full: Rect,
    number: Option<Rect>,
}

struct Way<'a> {
    piece: &'a Piece,
    path: Vec<Point>,
    words: Option<Rect>,
    ends: [&'a str; 2],
}

fn parts_of(path: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    path.windows(2).filter_map(|pair| match pair {
        [a, b] => Some((*a, *b)),
        _ => None,
    })
}

/// How far along `a` to `b` the stretch `c` to `d` runs closer than [`APART`], the two being
/// nearly parallel.
fn alongside((from, to): (Point, Point), (start, end): (Point, Point)) -> f64 {
    let (run, rise) = (to.0 - from.0, to.1 - from.1);
    let long = run.hypot(rise);
    let (over, up) = (end.0 - start.0, end.1 - start.1);
    let other = over.hypot(up);
    let turn = run.mul_add(up, -(rise * over));
    if long < 1.0 || other < 1.0 || turn.abs() > long * other * 0.09 {
        return 0.0;
    }
    let along = |p: Point| (p.0 - from.0).mul_add(run, (p.1 - from.1) * rise) / long;
    let beside = |p: Point| (p.0 - from.0).mul_add(rise, -((p.1 - from.1) * run)).abs() / long;
    if beside(start).min(beside(end)) >= APART - 0.5 {
        return 0.0;
    }
    let (first, last) = (along(start).min(along(end)), along(start).max(along(end)));
    last.min(long) - first.max(0.0)
}

/// Where two stretches cross, and the angle between them in degrees.
fn crossing((from, to): (Point, Point), (start, end): (Point, Point)) -> Option<(Point, f64)> {
    let (run, rise) = (to.0 - from.0, to.1 - from.1);
    let (over, up) = (end.0 - start.0, end.1 - start.1);
    let turn = run.mul_add(up, -(rise * over));
    if turn.abs() < 1e-6 {
        return None;
    }
    let (right, down) = (start.0 - from.0, start.1 - from.1);
    let here = right.mul_add(up, -(down * over)) / turn;
    let there = right.mul_add(rise, -(down * run)) / turn;
    let within = |t: f64| t > 0.001 && t < 0.999;
    (within(here) && within(there)).then(|| {
        let sine = turn.abs() / (run.hypot(rise) * over.hypot(up));
        (
            (run.mul_add(here, from.0), rise.mul_add(here, from.1)),
            sine.clamp(0.0, 1.0).asin().to_degrees(),
        )
    })
}

/// How much of the way is seen before its words and after them, neither under them nor under a
/// stack at either end.
fn seen(path: &[Point], words: Rect, hidden: &[Rect]) -> (f64, f64) {
    let (mut before, mut after, mut passed) = (0.0, 0.0, false);
    for (a, b) in parts_of(path) {
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        for i in (0..2_000_u32).take_while(|&i| f64::from(i) * 2.0 < long) {
            let at = f64::from(i) * 2.0 / long;
            let point = ((b.0 - a.0).mul_add(at, a.0), (b.1 - a.1).mul_add(at, a.1));
            if words.holds(point) {
                passed = true;
            } else if !hidden.iter().any(|h| h.holds(point)) {
                *(if passed { &mut after } else { &mut before }) += 2.0;
            }
        }
    }
    (before, after)
}

/// Whether one thing is inside another, however deep.
fn held(all: &BTreeMap<&str, &Piece>, inner: &str, outer: &str) -> bool {
    let mut holder = all.get(inner).and_then(|p| p.holder.as_deref());
    for _ in 0..8 {
        match holder {
            Some(key) if key == outer => return true,
            Some(key) => holder = all.get(key).and_then(|p| p.holder.as_deref()),
            None => return false,
        }
    }
    false
}

struct Board<'a> {
    all: BTreeMap<&'a str, &'a Piece>,
    shapes: Vec<Shape<'a>>,
    /// The names of areas and the diagram's own: nothing goes through them.
    names: Vec<(Rect, &'a str)>,
    ways: Vec<Way<'a>>,
    found: Vec<Broken>,
}

impl<'a> Board<'a> {
    fn new(pieces: &'a [Piece], countable: bool) -> Self {
        let all = pieces.iter().map(|p| (p.key.as_str(), p)).collect();
        let shapes = pieces
            .iter()
            .filter(|p| p.ends.is_none() && !p.framing && !is_area(&p.key))
            .map(|piece| {
                let rect = piece.rect();
                let counted = piece.mark.count.is_some();
                // In a flowchart a shape may become a stack after it is drawn: lines and words
                // keep off where its copies would be.
                let full = if counted || countable {
                    Rect::new(
                        rect.x,
                        rect.y - STACK,
                        rect.width + STACK,
                        rect.height + STACK,
                    )
                } else {
                    rect
                };
                // In a flowchart any shape may be given a number later, and none is then moved.
                let number = (counted || countable).then(|| count_at(rect));
                Shape {
                    piece,
                    full,
                    number,
                }
            })
            .collect();
        let names = pieces
            .iter()
            .filter_map(|p| {
                if is_area(&p.key) {
                    Some((name_at(p.rect(), &p.mark.label), p.name.as_str()))
                } else {
                    (p.key == TITLE_KEY).then(|| (p.rect(), p.name.as_str()))
                }
            })
            .collect();
        let ways = pieces
            .iter()
            .filter_map(|piece| {
                let [from, to] = piece.ends.as_ref()?;
                let path = path_of(&piece.mark);
                let words =
                    (!piece.mark.label.is_empty()).then(|| words_at(&path, &piece.mark.label));
                Some(Way {
                    piece,
                    path,
                    words,
                    ends: [from, to],
                })
            })
            .collect();
        Self {
            all,
            shapes,
            names,
            ways,
            found: Vec::new(),
        }
    }

    fn broke(&mut self, rule: &'static str, what: String) {
        // Every account of an arrow's fault begins with its name, after "words of" at most.
        let told = what.trim_start_matches("words of ");
        let ends = self
            .ways
            .iter()
            .filter(|w| told.starts_with(&w.piece.name))
            .max_by_key(|w| w.piece.name.len())
            .and_then(|w| w.piece.ends.clone());
        self.found.push(Broken { rule, what, ends });
    }

    fn shapes_apart(&mut self) {
        let mut close = Vec::new();
        for (i, a) in self.shapes.iter().enumerate() {
            for b in self.shapes.iter().skip(i.saturating_add(1)) {
                let nested = held(&self.all, &a.piece.key, &b.piece.key)
                    || held(&self.all, &b.piece.key, &a.piece.key);
                // Stacks or not: a copy reaching into the gap still leaves room.
                let near = a.piece.rect().grown(SHAPE_GAP / 2.0 - 0.5);
                if !nested && near.shared(b.piece.rect().grown(SHAPE_GAP / 2.0 - 0.5)) > 0.0 {
                    close.push(format!("{} against {}", a.piece.name, b.piece.name));
                }
            }
        }
        for what in close {
            self.broke("shapes", what);
        }
    }

    /// Whether a shape is one of an arrow's ends, or holds one.
    fn joins(&self, way: &Way<'_>, shape: &str) -> bool {
        way.ends
            .iter()
            .any(|end| *end == shape || held(&self.all, end, shape) || held(&self.all, shape, end))
    }

    fn ways_clear(&mut self) {
        let mut through = Vec::new();
        for way in &self.ways {
            let name = &way.piece.name;
            for shape in &self.shapes {
                let number = shape.number.filter(|n| n.crossed(&way.path));
                if number.is_some() {
                    through.push(format!("{name} through the number of {}", shape.piece.name));
                }
                if !self.joins(way, &shape.piece.key)
                    && shape.full.grown(CLEAR - 0.5).crossed(&way.path)
                {
                    through.push(format!("{name} by {}", shape.piece.name));
                }
            }
            for (at, of) in &self.names {
                if at.crossed(&way.path) {
                    through.push(format!("{name} through the name of {of}"));
                }
            }
            for other in &self.ways {
                let words = other.words.filter(|w| w.crossed(&way.path));
                if other.piece.key != way.piece.key && words.is_some() {
                    through.push(format!("{name} through the words of {}", other.piece.name));
                }
            }
        }
        for what in through {
            self.broke("through", what);
        }
    }

    fn words_clear(&mut self) {
        let edges: Vec<(Rect, &str)> = self
            .all
            .values()
            .filter(|p| is_area(&p.key))
            .flat_map(|p| borders(p.rect()).map(|edge| (edge, p.name.as_str())))
            .collect();
        let mut lies = Vec::new();
        for (i, way) in self.ways.iter().enumerate() {
            let Some(words) = way.words else { continue };
            let name = &way.piece.name;
            let around = words.grown(AIR);
            for shape in &self.shapes {
                let number = shape.number.is_some_and(|n| n.shared(around) > 0.0);
                if number || shape.full.shared(around) > 0.0 {
                    lies.push(format!("words of {name} on {}", shape.piece.name));
                }
            }
            for (at, of) in &self.names {
                if at.shared(around) > 0.0 {
                    lies.push(format!("words of {name} on the name of {of}"));
                }
            }
            if let Some((_, of)) = edges.iter().find(|(edge, _)| edge.shared(words) > 0.0) {
                lies.push(format!("words of {name} on the edge of {of}"));
            }
            for other in self.ways.iter().skip(i.saturating_add(1)) {
                if other.words.is_some_and(|o| o.shared(around) > 0.0) {
                    lies.push(format!("words of {name} on those of {}", other.piece.name));
                }
            }
        }
        for what in lies {
            self.broke("words", what);
        }
    }

    fn lines_seen(&mut self) {
        let mut hidden = Vec::new();
        for way in &self.ways {
            let stacks: Vec<Rect> = self
                .shapes
                .iter()
                .filter(|s| way.ends.contains(&s.piece.key.as_str()))
                .map(|s| s.full)
                .collect();
            let shows = way.words.map_or_else(
                || length(&way.path) >= LINE_BEFORE + LINE_HEAD,
                |words| {
                    let (before, after) = seen(&way.path, words, &stacks);
                    before >= LINE_BEFORE - 1.0 && after >= LINE_HEAD - 1.0
                },
            );
            if !shows {
                hidden.push(way.piece.name.clone());
            }
        }
        for what in hidden {
            self.broke("line", what);
        }
    }

    fn pairs(&mut self) {
        let mut found = Vec::new();
        for (i, a) in self.ways.iter().enumerate() {
            for b in self.ways.iter().skip(i.saturating_add(1)) {
                let mut beside: f64 = 0.0;
                for one in parts_of(&a.path) {
                    for other in parts_of(&b.path) {
                        beside = beside.max(alongside(one, other));
                        if let Some((at, angle)) = crossing(one, other) {
                            let cornered = [&a.path, &b.path].iter().any(|path| {
                                path.iter()
                                    .skip(1)
                                    .rev()
                                    .skip(1)
                                    .any(|p| (p.0 - at.0).hypot(p.1 - at.1) < CORNER)
                                    && !straight_at(path, at)
                            });
                            if angle < CROSSING || cornered {
                                let what = format!("{} and {}", a.piece.name, b.piece.name);
                                found.push(("crossing", what));
                            }
                        }
                    }
                }
                if beside > ALONGSIDE {
                    let what = format!("{} and {}", a.piece.name, b.piece.name);
                    found.push(("beside", what));
                }
            }
        }
        for (rule, what) in found {
            self.broke(rule, what);
        }
    }
}

/// Whether the points near `at` are on a straight run of the way: points put there for the words
/// are no corners.
fn straight_at(path: &[Point], at: Point) -> bool {
    path.windows(3).all(|w| match w {
        [a, b, c] if (b.0 - at.0).hypot(b.1 - at.1) < CORNER => {
            (b.0 - a.0)
                .mul_add(c.1 - b.1, -((b.1 - a.1) * (c.0 - b.0)))
                .abs()
                < 1.0
        }
        _ => true,
    })
}

/// Every promise the pieces of a graph break. `countable` for a flowchart, where any shape may
/// be given a number later.
pub(super) fn broken(pieces: &[Piece], countable: bool) -> Vec<Broken> {
    let mut board = Board::new(pieces, countable);
    board.shapes_apart();
    board.ways_clear();
    board.words_clear();
    board.lines_seen();
    board.pairs();
    board.found
}
