//! What every flowchart, state diagram and tables plan keeps to, and the check of a finished one
//! against it. The same check decides whether a layout is laid out again, and what the tests
//! count.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_1_SQRT_2;

use crate::domain::page::{Form, Head, Kind};
use crate::scene::{Point, Rect, length, path_of, way_round};

use super::geometry::{FONT, count, room};
use super::nodes::words_at;
use super::{Piece, TITLE_KEY, is_area};

/// Two arrows never run side by side closer than this for `ALONGSIDE` or more: 32 is the wish.
pub(super) const APART: f64 = 24.0;
/// Except for a stretch shorter than this, as where both arrive at one shape.
pub(super) const ALONGSIDE: f64 = 40.0;
/// The room wished for between two arrows that run side by side.
pub(super) const WISH: f64 = 32.0;
/// The least room between an arrow and the border of an area it runs along.
pub(super) const EDGE: f64 = 16.0;
/// The least room between two shapes.
pub(crate) const SHAPE_GAP: f64 = 40.0;
/// The least room between an arrow and a shape it doesn't join.
pub(super) const CLEAR: f64 = 24.0;
/// The least room round the words of an arrow.
pub(super) const AIR: f64 = 8.0;
/// The least of an arrow seen before its words, past any stack at its start.
pub(super) const LINE_BEFORE: f64 = 14.0;
/// The least of it seen after them, where the head is.
pub(super) const LINE_HEAD: f64 = 22.0;
/// The least angle, in degrees, at which two arrows cross.
pub(super) const CROSSING: f64 = 30.0;
/// No two arrows cross this near a corner of either.
pub(super) const CORNER: f64 = 8.0;
/// The least of the last stretch into an end that has a mark: any less and the mark is tiny.
pub(super) const HEAD_ROOM: f64 = 24.0;
/// The least between the two sides of an arrow from a thing back to itself.
pub(super) const LOOP_WIDE: f64 = 24.0;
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

impl Broken {
    /// A line too close to something is a small matter beside an arrow through a part.
    pub(super) fn is_soft(&self) -> bool {
        matches!(self.rule, "beside" | "edge" | "round")
    }
}

/// A promise broken, and by what, in the diagram's own names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Broken {
    /// `shapes`, `through`, `words`, `beside`, `line`, `crossing`, `touching`, `edge`, `head`,
    /// `loop` or `into`.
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
    /// The ends and the places where it turns: the points put there for the words are left out.
    turns: Vec<Point>,
    words: Option<Rect>,
    ends: [&'a str; 2],
}

fn parts_of(path: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    path.windows(2).filter_map(|pair| match pair {
        [a, b] => Some((*a, *b)),
        _ => None,
    })
}

/// The ends of a way and the points where it turns.
pub(super) fn turns_of(path: &[Point]) -> Vec<Point> {
    let mut found: Vec<Point> = Vec::with_capacity(path.len());
    for &next in path {
        if let [.., before, last] = found.as_slice() {
            let (run, rise) = (last.0 - before.0, last.1 - before.1);
            let (over, up) = (next.0 - last.0, next.1 - last.1);
            // On the same line, going the same way: `last` is no turn.
            let turn = run.mul_add(up, -(rise * over));
            if turn.abs() < run.hypot(rise).max(1.0) && run.mul_add(over, rise * up) >= 0.0 {
                found.pop();
            }
        }
        found.push(next);
    }
    found
}

/// How far a point is from the nearest point of a way.
fn away(point: Point, path: &[Point]) -> f64 {
    parts_of(path)
        .map(|(a, b)| {
            let (run, rise) = (b.0 - a.0, b.1 - a.1);
            let along = (point.0 - a.0).mul_add(run, (point.1 - a.1) * rise);
            let at = (along / run.mul_add(run, rise * rise).max(1e-9)).clamp(0.0, 1.0);
            (run.mul_add(at, a.0) - point.0).hypot(rise.mul_add(at, a.1) - point.1)
        })
        .fold(f64::INFINITY, f64::min)
}

/// `path` with points added so that `middle`, on its stretch `part`, is in the middle of them,
/// where the page writes an arrow's words. The two points next to the words are `half` from it,
/// and any more that are needed stand between them, so that the ends keep their length.
pub(super) fn around(path: &[Point], part: usize, middle: Point, half: f64) -> Vec<Point> {
    let (Some(&a), Some(&b)) = (path.get(part), path.get(part.saturating_add(1))) else {
        return path.to_vec();
    };
    let toward = |p: Point, far: f64| {
        let by = far / (p.0 - middle.0).hypot(p.1 - middle.1).max(1.0);
        (
            (p.0 - middle.0).mul_add(by, middle.0),
            (p.1 - middle.1).mul_add(by, middle.1),
        )
    };
    let mut before: Vec<Point> = path.iter().take(part.saturating_add(1)).copied().collect();
    let mut after: Vec<Point> = path.iter().skip(part.saturating_add(1)).copied().collect();
    let more = before.len().abs_diff(after.len());
    let short_before = before.len() < after.len();
    let step = half / count(more.saturating_add(2));
    before.push(toward(a, half));
    let mut near = vec![toward(b, half)];
    for i in 1..=more {
        let far = step.mul_add(-count(i), half);
        if short_before {
            before.push(toward(a, far));
        } else {
            near.push(toward(b, far));
        }
    }
    before.push(toward(a, step));
    near.push(toward(b, step));
    before.extend(near.into_iter().rev());
    before.append(&mut after);
    before
}

/// How far along `a` to `b` the stretch `c` to `d` runs closer than `apart`, the two being
/// nearly parallel.
fn alongside((from, to): (Point, Point), (start, end): (Point, Point), apart: f64) -> f64 {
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
    if beside(start).min(beside(end)) >= apart - 0.5 {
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
    /// The one arrow to look at, when only what it has a part in is asked for.
    only: Option<usize>,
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
                let turns = turns_of(&path);
                Some(Way {
                    piece,
                    path,
                    turns,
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
            only: None,
            found: Vec::new(),
        }
    }

    /// Whether what arrow `i` does is asked for.
    fn asked(&self, i: usize) -> bool {
        self.only.is_none_or(|one| one == i)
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
        for (i, way) in self.ways.iter().enumerate() {
            let name = &way.piece.name;
            for shape in self.shapes.iter().filter(|_| self.asked(i)) {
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
            for (at, of) in self.names.iter().filter(|_| self.asked(i)) {
                if at.crossed(&way.path) {
                    through.push(format!("{name} through the name of {of}"));
                }
            }
            for (j, other) in self.ways.iter().enumerate() {
                if !self.asked(i) && !self.asked(j) {
                    continue;
                }
                let words = other.words.filter(|w| w.grown(AIR).crossed(&way.path));
                if other.piece.key != way.piece.key && words.is_some() {
                    through.push(format!("{name} through the words of {}", other.piece.name));
                }
            }
        }
        for what in through {
            self.broke("through", what);
        }
    }

    /// Arrows through an area that neither end is in, where a way round is not much longer.
    fn areas_round(&mut self) {
        let mut through = Vec::new();
        for (_, way) in self.ways.iter().enumerate().filter(|&(i, _)| self.asked(i)) {
            for piece in self.all.values().filter(|p| is_area(&p.key)) {
                if self.joins(way, &piece.key)
                    || !piece.rect().grown(-3.0).crossed(&way.path)
                    || !way_round(&way.path, piece.rect())
                {
                    continue;
                }
                through.push(format!(
                    "{} through the area {}",
                    way.piece.name, piece.name
                ));
            }
        }
        for what in through {
            self.broke("round", what);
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
            for shape in self.shapes.iter().filter(|_| self.asked(i)) {
                let number = shape.number.is_some_and(|n| n.shared(around) > 0.0);
                if number || shape.full.shared(around) > 0.0 {
                    lies.push(format!("words of {name} on {}", shape.piece.name));
                }
            }
            for (at, of) in self.names.iter().filter(|_| self.asked(i)) {
                if at.shared(around) > 0.0 {
                    lies.push(format!("words of {name} on the name of {of}"));
                }
            }
            let on = edges.iter().find(|(edge, _)| edge.shared(words) > 0.0);
            if let Some((_, of)) = on.filter(|_| self.asked(i)) {
                lies.push(format!("words of {name} on the edge of {of}"));
            }
            for (j, other) in self.ways.iter().enumerate().skip(i.saturating_add(1)) {
                if !self.asked(i) && !self.asked(j) {
                    continue;
                }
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
        for (_, way) in self.ways.iter().enumerate().filter(|&(i, _)| self.asked(i)) {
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
            for (j, b) in self.ways.iter().enumerate().skip(i.saturating_add(1)) {
                if !self.asked(i) && !self.asked(j) {
                    continue;
                }
                let mut beside: f64 = 0.0;
                let touches = |one: &[Point], other: &[Point]| {
                    one.iter().any(|&p| away(p, other) < CORNER - 0.5)
                };
                if touches(&a.turns, &b.turns) || touches(&b.turns, &a.turns) {
                    let what = format!("{} and {}", a.piece.name, b.piece.name);
                    found.push(("touching", what));
                }
                for one in parts_of(&a.turns) {
                    for other in parts_of(&b.turns) {
                        beside = beside.max(alongside(one, other, APART));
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
                if beside >= ALONGSIDE - 0.5 {
                    let what = format!("{} and {}", a.piece.name, b.piece.name);
                    found.push(("beside", what));
                }
            }
        }
        for (rule, what) in found {
            self.broke(rule, what);
        }
    }

    /// Arrows that run beside the edge of an area, where line and edge read as one.
    fn edges_clear(&mut self) {
        let areas: Vec<(&str, [(Point, Point); 4])> = self
            .all
            .values()
            .filter(|p| is_area(&p.key))
            .map(|p| (p.name.as_str(), sides(p.rect())))
            .collect();
        let mut found = Vec::new();
        for (_, way) in self.ways.iter().enumerate().filter(|&(i, _)| self.asked(i)) {
            for (of, edges) in &areas {
                let runs = edges.iter().any(|&edge| {
                    let along: f64 = parts_of(&way.turns)
                        .map(|part| alongside(edge, part, EDGE).max(0.0))
                        .sum();
                    along >= ALONGSIDE - 0.5
                });
                if runs {
                    found.push(format!("{} along the edge of {of}", way.piece.name));
                }
            }
        }
        for what in found {
            self.broke("edge", what);
        }
    }

    /// Marks at the ends of arrows that have no room to be drawn in full.
    fn heads_full(&mut self) {
        let mut found = Vec::new();
        for (_, way) in self.ways.iter().enumerate().filter(|&(i, _)| self.asked(i)) {
            let marked = |mark: Option<Head>| mark.is_some_and(|m| m != Head::None);
            let long = |part: Option<(Point, Point)>| {
                part.is_none_or(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1) >= HEAD_ROOM - 0.5)
            };
            let first = marked(way.piece.mark.tail) && !long(parts_of(&way.path).next());
            let last = marked(way.piece.mark.head) && !long(parts_of(&way.path).last());
            if first || last {
                found.push(way.piece.name.clone());
            }
        }
        for what in found {
            self.broke("head", what);
        }
    }

    /// Arrows that run along a shape where they should go into it, or out of it.
    fn goes_in(&mut self) {
        let mut found = Vec::new();
        for (_, way) in self.ways.iter().enumerate().filter(|&(i, _)| self.asked(i)) {
            let first = way.turns.first().zip(way.turns.get(1));
            let last = way.turns.iter().rev().nth(1).zip(way.turns.last());
            let along = [
                (way.ends[0], first.map(|(&end, &next)| (next, end))),
                (way.ends[1], last.map(|(&next, &end)| (next, end))),
            ]
            .into_iter()
            .any(|(key, stretch)| {
                let shape = self.all.get(key);
                shape
                    .zip(stretch)
                    .is_some_and(|(shape, (next, end))| !straight_on(shape, next, end))
            });
            if along {
                found.push(way.piece.name.clone());
            }
        }
        for what in found {
            self.broke("into", what);
        }
    }

    /// An arrow from a thing back to itself has to be seen as a loop: outside it, and open.
    fn loops_open(&mut self) {
        let mut found = Vec::new();
        for (_, way) in self.ways.iter().enumerate().filter(|&(i, _)| self.asked(i)) {
            if way.ends[0] != way.ends[1] {
                continue;
            }
            let ends = way.turns.first().zip(way.turns.last());
            let shut = ends.is_some_and(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1) < LOOP_WIDE - 0.5);
            let thin = parts_of(&way.turns).enumerate().any(|(i, one)| {
                parts_of(&way.turns)
                    .skip(i.saturating_add(2))
                    // Sides, not the little step of a jog: as with two arrows.
                    .any(|other| alongside(one, other, LOOP_WIDE) > ALONGSIDE)
            });
            let inside = self
                .all
                .get(way.ends[0])
                .is_some_and(|p| p.rect().grown(-1.0).crossed(&way.path));
            if shut || thin || inside {
                found.push(way.piece.name.clone());
            }
        }
        for what in found {
            self.broke("loop", what);
        }
    }
}

/// How far to either side of the middle of a side an arrow may meet a shape that is not
/// square-cornered, `across` its top or bottom, and still go straight enough into its outline.
pub(super) fn oval_reach(rect: Rect, across: bool) -> f64 {
    let (wide, tall) = (rect.width / 2.0, rect.height / 2.0);
    let along = if across { wide } else { tall };
    // At most the middle two fifths, and less where the outline slopes away sooner.
    (along * 0.9 * along / wide.hypot(tall).max(1.0)).min(along * 0.4)
}

/// Whether the stretch from `next` to the arrow's `end` at `shape` goes into it within 45 degrees
/// of straight on. A shape that is not square-cornered is taken as the oval that fills its room.
fn straight_on(shape: &Piece, next: Point, end: Point) -> bool {
    let rect = shape.rect();
    let (run, rise) = (end.0 - next.0, end.1 - next.1);
    let long = run.hypot(rise);
    if long < 1.0 {
        return true;
    }
    let near = |(x, y): Point| {
        let toward = -(run.mul_add(x, rise * y)) / (long * x.hypot(y).max(1e-9));
        toward >= FRAC_1_SQRT_2 - 1e-3
    };
    let mark = &shape.mark;
    let oval = matches!(mark.kind, Kind::Circle | Kind::Diamond)
        || matches!(
            mark.form,
            Some(Form::Cloud | Form::Person | Form::Start | Form::End)
        );
    if oval {
        let (x, y) = rect.centre();
        let (wide, tall) = (rect.width.max(1.0) / 2.0, rect.height.max(1.0) / 2.0);
        return near(((end.0 - x) / (wide * wide), (end.1 - y) / (tall * tall)));
    }
    // The side it stops at. From inside, as out to an area that holds where it starts, the way in
    // is the way out.
    let out = if rect.grown(-0.5).holds(end) {
        -1.0
    } else {
        1.0
    };
    let sides = sides(rect);
    let normals = [(0.0, -out), (0.0, out), (-out, 0.0), (out, 0.0)];
    let far = sides.map(|side| away(end, &<[Point; 2]>::from(side)));
    let least = far.into_iter().fold(f64::INFINITY, f64::min);
    far.into_iter()
        .zip(normals)
        .any(|(distance, normal)| distance <= least + 1.0 && near(normal))
}

/// The four sides of an area, as stretches.
pub(super) fn sides(area: Rect) -> [(Point, Point); 4] {
    let (left, top, right, bottom) = (area.x, area.y, area.right(), area.bottom());
    [
        ((left, top), (right, top)),
        ((left, bottom), (right, bottom)),
        ((left, top), (left, bottom)),
        ((right, top), (right, bottom)),
    ]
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

impl Board<'_> {
    fn arrows(&mut self) {
        self.ways_clear();
        self.areas_round();
        self.words_clear();
        self.lines_seen();
        self.pairs();
        self.edges_clear();
        self.heads_full();
        self.loops_open();
        self.goes_in();
    }
}

/// Every promise the pieces of a graph break. `countable` for a flowchart, where any shape may
/// be given a number later.
pub(super) fn broken(pieces: &[Piece], countable: bool) -> Vec<Broken> {
    let mut board = Board::new(pieces, countable);
    board.shapes_apart();
    board.arrows();
    board.found
}

/// How many pairs of arrows, one of them the arrow with this key, run closer than the wish of
/// `WISH` for `ALONGSIDE` or more: not a broken promise, but worse than it could be.
pub(super) fn tight_with(pieces: &[Piece], countable: bool, key: &str) -> usize {
    let mut board = Board::new(pieces, countable);
    board.only = board.ways.iter().position(|w| w.piece.key == key);
    let mut tight = 0_usize;
    for (i, a) in board.ways.iter().enumerate() {
        for (j, b) in board.ways.iter().enumerate().skip(i.saturating_add(1)) {
            if !board.asked(i) && !board.asked(j) {
                continue;
            }
            let beside = parts_of(&a.turns)
                .flat_map(|one| parts_of(&b.turns).map(move |other| alongside(one, other, WISH)))
                .fold(0.0_f64, f64::max);
            if beside >= ALONGSIDE - 0.5 {
                tight = tight.saturating_add(1);
            }
        }
    }
    tight
}

/// How many promises are broken that the arrow with this key has a part in: what changing only
/// that arrow can change.
pub(super) fn broken_with(pieces: &[Piece], countable: bool, key: &str) -> Faults {
    let mut board = Board::new(pieces, countable);
    board.only = board.ways.iter().position(|w| w.piece.key == key);
    board.arrows();
    let soft = board.found.iter().filter(|b| b.is_soft()).count();
    Faults {
        hard: board.found.len().saturating_sub(soft),
        soft,
    }
}

/// What is broken: faults the agent answers for, then lines that are too close to something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Faults {
    pub(super) hard: usize,
    pub(super) soft: usize,
}

impl Faults {
    pub(super) const fn count(self) -> usize {
        self.hard.saturating_add(self.soft)
    }
}
