//! Arrows laid on tracks, for a graph whose arrows can't all be drawn as they are: level and
//! upright lines on a fine grid, each with its words on a stretch of its own. A track carries one
//! arrow, so no two lie on each other; shapes, numbers, names and words are closed to lines; and
//! where two cross, both go straight on. What can't be laid is given more room and tried again.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

use crate::scene::{CELL, Point, Rect, pixel};

use super::geometry::count;
use super::graph::{End, Input, Placed};
use super::keep;
use super::promises::{
    AIR, APART, CLEAR, EDGE, HEAD_ROOM, LINE_HEAD, LOOP_WIDE, SHAPE_GAP, STACK, around, borders,
    count_at, name_at, oval_reach, sides, turns_of,
};

/// The room between two tracks: more than two arrows side by side must have.
const TRACK: f64 = 16.0;
/// How far beyond everything the tracks go.
const MARGIN: f64 = 112.0;
/// Where an arrow stops short of the shape it joins.
const GAP: f64 = 6.0;
/// The most tracks each way: a diagram beyond this is not laid on tracks at all.
const MOST: usize = 700;
/// How often the arrows near one that found no way are taken up and laid again, before more
/// room is made.
const RIP_UPS: usize = 12;
/// The room kept round a thing where there is not the room that is wished for.
const LEAST_CLEAR: f64 = 14.0;
/// How often room is made before giving up.
const ROUNDS: usize = 8;

const SHUT: u8 = 1;
const LEVEL: u8 = 2;
const UPRIGHT: u8 = 4;
const CORNER: u8 = 8;
/// No words go over a point: something is there, or within a track of it.
const WORDLESS: u8 = 16;
/// No line runs level here, nor upright: an area's edge is just beside.
const NO_LEVEL: u8 = 32;
const NO_UPRIGHT: u8 = 64;

/// What a step through an area the arrow has no part in costs, in steps of a track: going round
/// is worth up to half as much again.
const FOREIGN: u32 = 4;
/// The cost of a turn and of crossing another arrow, in steps of a track.
const TURN: u32 = 6;
/// How near a corner of an arrow that stays no other may pass.
const CORNERED: f64 = 8.0;
const CROSS: u32 = 8;

/// An arrow to lay: its ends, and the room its words need in long lines and in short ones.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wanted {
    pub(super) from: End,
    pub(super) to: End,
    pub(super) words: Option<[(f64, f64); 2]>,
}

/// An arrow that is drawn already and stays: it is only marked, so that others keep off it.
#[derive(Debug, Clone)]
pub(super) struct Kept {
    pub(super) path: Vec<Point>,
    pub(super) words: Option<Rect>,
}

/// An arrow as laid: its way, with the words in the middle of its points, and whether they are
/// in short lines.
#[derive(Debug, Clone, Default)]
pub(super) struct Laid {
    pub(super) path: Vec<Point>,
    pub(super) narrow: bool,
}

/// What one laid arrow takes up, so that it can be taken away and the rest put back.
#[derive(Debug, Default)]
struct Trace {
    marks: Vec<(usize, u8)>,
    words: Option<Rect>,
}

/// What arrows keep off, besides each other.
#[derive(Debug, Default)]
pub(super) struct Solid {
    /// Each part with the copies of its stack, and where its number is or may come to be.
    pub(super) numbers: Vec<Option<Rect>>,
    /// Whether each part may become a stack.
    pub(super) stacked: Vec<bool>,
    /// Whether each part's outline pulls in at its corners, as a cloud or a diamond does.
    pub(super) rounded: Vec<bool>,
    /// The names of the areas, by their width.
    pub(super) names: Vec<String>,
    /// What the person drew.
    pub(super) theirs: Vec<Rect>,
}

/// Right, left, down, up.
const WAYS: [(isize, isize); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

const fn level(way: usize) -> bool {
    way < 2
}

const fn back(way: usize) -> usize {
    way ^ 1
}

/// Where an arrow may leave or reach a thing: the point beside it, and the first track out.
#[derive(Debug, Clone, Copy)]
struct Port {
    edge: Point,
    node: usize,
    /// The way out of the thing.
    out: usize,
}

#[derive(Clone)]
struct Grid {
    left: f64,
    top: f64,
    columns: usize,
    rows: usize,
    marks: Vec<u8>,
    /// Everything no line and no words may lie on.
    closed: Vec<Rect>,
    /// The words laid so far.
    written: Vec<Rect>,
    /// Areas the arrow being laid has no part in: it goes round them where that is not much
    /// longer.
    foreign: Vec<Rect>,
    /// Whether the track beside a laid line is shut to lines that run the same way, so that two
    /// stand 32 px apart.
    spaced: bool,
}

/// The first whole number of tracks that is at least `tracks`, and no more than [`MOST`]. Asked
/// at every step of every search, so worked out rather than counted up to.
fn number_of(tracks: f64) -> usize {
    usize::try_from(pixel(tracks.ceil())).map_or(0, |n| n.min(MOST))
}

impl Grid {
    fn new(all: Rect, closed: Vec<Rect>) -> Option<Self> {
        let left = ((all.x - MARGIN) / TRACK).floor() * TRACK;
        let top = ((all.y - MARGIN) / TRACK).floor() * TRACK;
        let columns = number_of((all.right() + MARGIN - left) / TRACK);
        let rows = number_of((all.bottom() + MARGIN - top) / TRACK);
        if columns >= MOST || rows >= MOST {
            return None;
        }
        let mut grid = Self {
            left,
            top,
            columns,
            rows,
            marks: vec![0; columns.saturating_mul(rows)],
            closed: Vec::new(),
            written: Vec::new(),
            foreign: Vec::new(),
            spaced: true,
        };
        for rect in &closed {
            grid.shut(*rect);
            grid.wordless(*rect);
        }
        grid.closed = closed;
        Some(grid)
    }

    fn at(&self, node: usize) -> Point {
        let columns = self.columns.max(1);
        let (row, column) = (
            node.checked_div(columns).unwrap_or(0),
            node.checked_rem(columns).unwrap_or(0),
        );
        (
            count(column).mul_add(TRACK, self.left),
            count(row).mul_add(TRACK, self.top),
        )
    }

    fn even(&self, node: usize) -> bool {
        let columns = self.columns.max(1);
        let (row, column) = (node.checked_div(columns), node.checked_rem(columns));
        row.zip(column)
            .is_some_and(|(r, c)| r.saturating_add(c).is_multiple_of(2))
    }

    fn node(&self, column: usize, row: usize) -> Option<usize> {
        (column < self.columns && row < self.rows)
            .then(|| row.saturating_mul(self.columns).saturating_add(column))
    }

    fn next(&self, node: usize, way: usize) -> Option<usize> {
        let columns = self.columns.max(1);
        let (row, column) = (node.checked_div(columns)?, node.checked_rem(columns)?);
        let (dx, dy) = *WAYS.get(way)?;
        self.node(column.checked_add_signed(dx)?, row.checked_add_signed(dy)?)
    }

    /// The point `steps` further on from `node`, if the grid reaches it.
    fn further(&self, node: usize, way: usize, steps: usize) -> Option<usize> {
        let columns = self.columns.max(1);
        let (row, column) = (node.checked_div(columns)?, node.checked_rem(columns)?);
        let (dx, dy) = *WAYS.get(way)?;
        let by = isize::try_from(steps).ok()?;
        self.node(
            column.checked_add_signed(dx.saturating_mul(by))?,
            row.checked_add_signed(dy.saturating_mul(by))?,
        )
    }

    /// The tracks whose points are within `from` to `to`.
    fn span(from: f64, to: f64, start: f64, most: usize) -> std::ops::Range<usize> {
        let first = number_of(((from - start) / TRACK).ceil().max(0.0));
        let after = number_of(((to - start) / TRACK).floor().max(-1.0) + 1.0);
        first.min(most)..after.min(most)
    }

    fn shut(&mut self, rect: Rect) {
        self.mark_over(rect, SHUT);
    }

    fn mark_over(&mut self, rect: Rect, flag: u8) {
        for row in Self::span(rect.y, rect.bottom(), self.top, self.rows) {
            for column in Self::span(rect.x, rect.right(), self.left, self.columns) {
                if let Some(mark) = self.node(column, row).and_then(|n| self.marks.get_mut(n)) {
                    *mark |= flag;
                }
            }
        }
    }

    fn mark(&self, node: usize) -> u8 {
        self.marks.get(node).copied().unwrap_or(SHUT)
    }

    /// Whether a line going `way` may come to `node`.
    fn open(&self, node: usize, way: usize) -> bool {
        let taken = if level(way) {
            LEVEL | NO_LEVEL
        } else {
            UPRIGHT | NO_UPRIGHT
        };
        self.mark(node) & (SHUT | CORNER | taken) == 0
    }

    /// Whether a line may turn here: no other arrow passes or turns here.
    fn free(&self, node: usize) -> bool {
        self.mark(node) & (LEVEL | UPRIGHT | CORNER) == 0
    }

    /// Keeps lines from running beside the edges of an area. They may still cross them.
    fn beside(&mut self, area: Rect) {
        for ((a, b), (from, to)) in sides(area).into_iter().map(|side| (side, side)) {
            let near = EDGE - 0.5;
            let strip = Rect::new(a.0, a.1, b.0 - a.0, b.1 - a.1);
            let level_side = (to.1 - from.1).abs() < 1.0;
            let (strip, flag) = if level_side {
                (
                    Rect::new(strip.x, strip.y - near, strip.width, near * 2.0),
                    NO_LEVEL,
                )
            } else {
                (
                    Rect::new(strip.x - near, strip.y, near * 2.0, strip.height),
                    NO_UPRIGHT,
                )
            };
            self.mark_over(strip, flag);
        }
    }

    /// Whether the way from a port to its first track is long enough to turn at once: a head
    /// drawn on a shorter stretch is tiny.
    fn roomy(&self, port: &Port) -> bool {
        let at = self.at(port.node);
        (at.0 - port.edge.0).hypot(at.1 - port.edge.1) >= HEAD_ROOM - 0.5
    }

    /// Keeps words off `rect` and a track round it, so that words reaching onto it can be told
    /// from the points they cover.
    fn wordless(&mut self, rect: Rect) {
        self.mark_over(rect.grown(TRACK), WORDLESS);
    }

    /// Whether words may be written over `rect`: nothing is there.
    fn clear(&self, rect: Rect) -> bool {
        let around = rect.grown(AIR);
        let rows = Self::span(around.y, around.bottom(), self.top, self.rows);
        let columns = Self::span(around.x, around.right(), self.left, self.columns);
        rows.into_iter().all(|row| {
            columns.clone().all(|column| {
                self.node(column, row)
                    .is_some_and(|n| self.mark(n) & (LEVEL | UPRIGHT | WORDLESS) == 0)
            })
        })
    }

    /// Where arrows may leave or reach a thing at `rect`, reaching as far as `full` with its
    /// stack. `inward` for an area joined from inside it.
    fn ports(&self, rect: Rect, full: Rect, inward: bool, rounded: bool) -> Vec<Port> {
        let mut found = Vec::new();
        for side in 0..4 {
            let across = !level(side);
            // Near the corner of a cloud an arrow would stop short of the outline, and run
            // along it more than into it.
            let long = if across { rect.width } else { rect.height };
            let off = if rounded {
                long / 2.0 - oval_reach(rect, across)
            } else {
                6.0
            };
            let (from, to, start, most) = if across {
                (rect.x + off, rect.right() - off, self.left, self.columns)
            } else {
                (rect.y + off, rect.bottom() - off, self.top, self.rows)
            };
            for track in Self::span(from, to, start, most) {
                if let Some(port) = self.port(rect, full, side, track, inward) {
                    found.push(port);
                }
            }
        }
        found
    }

    fn port(
        &self,
        rect: Rect,
        full: Rect,
        side: usize,
        track: usize,
        inward: bool,
    ) -> Option<Port> {
        let along = count(track).mul_add(TRACK, if level(side) { self.top } else { self.left });
        let out = if inward { back(side) } else { side };
        // Where it starts, and how far out it has to go to be clear of the thing.
        let (edge, past) = match side {
            0 => ((rect.right(), along), full.right()),
            1 => ((rect.x, along), full.x),
            2 => ((along, rect.bottom()), full.bottom()),
            _ => ((along, rect.y), full.y),
        };
        let (dx, dy) = *WAYS.get(out)?;
        let step = |by: f64| {
            (
                count(dx.unsigned_abs()) * by.copysign(if dx < 0 { -1.0 } else { 1.0 }),
                count(dy.unsigned_abs()) * by.copysign(if dy < 0 { -1.0 } else { 1.0 }),
            )
        };
        let (gx, gy) = step(GAP);
        let edge = (edge.0 + gx, edge.1 + gy);
        let clear = if self.spaced { CLEAR } else { LEAST_CLEAR };
        let reach = if inward {
            clear
        } else if level(side) {
            (past - (edge.0 - gx)).abs() + clear
        } else {
            (past - (edge.1 - gy)).abs() + clear
        };
        // The first track at least that far out.
        let from = if level(out) {
            (edge.0 - gx, self.left)
        } else {
            (edge.1 - gy, self.top)
        };
        let forward = dx.saturating_add(dy) > 0;
        let tracks = (from.0 + if forward { reach } else { -reach } - from.1) / TRACK;
        let first = number_of(if forward {
            tracks.ceil()
        } else {
            tracks.floor()
        });
        let node = if level(out) {
            self.node(first, track)?
        } else {
            self.node(track, first)?
        };
        let end = self.at(node);
        // The way there must not pass through anything but what the arrow is leaving.
        let own = |r: &Rect| r.grown(-1.0).shared(rect) > 0.0 && r.contains(rect);
        let blocked = self
            .closed
            .iter()
            .chain(&self.written)
            .filter(|r| !own(r))
            .any(|r| r.crossed_by(edge, end));
        (!blocked && self.open(node, out)).then_some(Port { edge, node, out })
    }
}

/// What a search writes in, kept from one to the next: only what was touched is wiped.
#[derive(Default)]
struct Room {
    cost: Vec<u32>,
    came: Vec<usize>,
    touched: Vec<usize>,
    queue: BinaryHeap<Reverse<(u32, u32, usize)>>,
}

impl Room {
    fn wipe(&mut self, states: usize) {
        for &at in &self.touched {
            if let Some(cost) = self.cost.get_mut(at) {
                *cost = u32::MAX;
            }
            if let Some(came) = self.came.get_mut(at) {
                *came = usize::MAX;
            }
        }
        self.cost.resize(states, u32::MAX);
        self.came.resize(states, usize::MAX);
        self.touched.clear();
        self.queue.clear();
    }
}

/// How hurried the search for an arrow's way is.
const HASTE: u32 = 3;
/// The most states one search looks at, for each point of the grid: an arrow that needs more has
/// no good way. A long arrow across a large diagram needs most of them.
const PATIENCE: usize = 3;

/// One search for one arrow.
struct Search<'a> {
    grid: &'a Grid,
    /// The words to find room for, in long lines and in short ones.
    words: Option<[(f64, f64); 2]>,
    room: &'a mut Room,
    goal: Rect,
    /// How much a step towards the goal counts beyond the way so far: the more, the fewer states
    /// are looked at, for a way hardly longer.
    haste: u32,
}

/// A state is a node, the way the line is going there, and what has become of the words.
const PER_NODE: usize = 12;

const fn state(node: usize, way: usize, written: usize) -> usize {
    node.saturating_mul(PER_NODE)
        .saturating_add(way.saturating_mul(3))
        .saturating_add(written)
}

const fn parts(state: usize) -> (usize, usize, usize) {
    let rest = state % PER_NODE;
    (state / PER_NODE, rest / 3, rest % 3)
}

impl Search<'_> {
    fn reach(&mut self, to: usize, from: usize, cost: u32) {
        let Some(best) = self.room.cost.get_mut(to) else {
            return;
        };
        if cost >= *best {
            return;
        }
        *best = cost;
        self.room.touched.push(to);
        if let Some(came) = self.room.came.get_mut(to) {
            *came = from;
        }
        let (node, ..) = parts(to);
        let (x, y) = self.grid.at(node);
        let goal = self.goal;
        let far = (goal.x - x).max(x - goal.right()).max(0.0)
            + (goal.y - y).max(y - goal.bottom()).max(0.0);
        let ahead = u32::try_from(number_of((far / TRACK).floor().max(0.0))).unwrap_or(0);
        let heading = ahead.saturating_mul(self.haste);
        self.room
            .queue
            .push(Reverse((cost.saturating_add(heading), cost, to)));
    }

    /// Whether the way that led here already runs through `room`: an arrow keeps off its own
    /// words too.
    fn passed(&self, here: usize, room: Rect) -> bool {
        let around = room.grown(AIR);
        let mut now = here;
        let mut at = self.grid.at(parts(here).0);
        for _ in 0..self.room.cost.len() {
            let Some(&before) = self.room.came.get(now) else {
                break;
            };
            if before == usize::MAX {
                break;
            }
            let then = self.grid.at(parts(before).0);
            if around.crossed_by(then, at) {
                return true;
            }
            (now, at) = (before, then);
        }
        false
    }

    /// The words on a straight stretch from here, the line and head showing on both sides.
    fn stretch(&mut self, from: usize, cost: u32) {
        let (start, way, written) = parts(from);
        // Without words, the two ends out of the shapes are line and head enough.
        let Some(words) = self.words else { return };
        // Every other point is enough to start from, and half the work.
        if written != 0 || !self.grid.even(start) {
            return;
        }
        for (kind, (wide, tall)) in words.into_iter().enumerate() {
            let long = if level(way) { wide } else { tall };
            let need = LINE_HEAD.mul_add(2.0, long);
            let steps = number_of((need / TRACK).ceil());
            // Off the grid, or as cheap a way to the far end already: nothing to look for, and
            // looking is the dear part.
            let Some(end) = self.grid.further(start, way, steps) else {
                continue;
            };
            let written = state(end, way, kind.saturating_add(1));
            let least = cost
                .saturating_add(u32::try_from(steps).unwrap_or(0))
                .saturating_add(u32::try_from(kind).unwrap_or(0));
            if self
                .room
                .cost
                .get(written)
                .is_some_and(|&best| best <= least)
            {
                continue;
            }
            let mut node = start;
            let mut crossed = 0_u32;
            let mut reached = 0_usize;
            for _ in 0..steps {
                let Some(next) = self.grid.next(node, way) else {
                    break;
                };
                if !self.grid.open(next, way) {
                    break;
                }
                node = next;
                reached = reached.saturating_add(1);
                if !self.grid.free(node) {
                    crossed = crossed.saturating_add(1);
                }
            }
            if reached < steps {
                continue;
            }
            // Short lines are read a little less easily.
            let dear = least.saturating_add(crossed.saturating_mul(CROSS));
            if self
                .room
                .cost
                .get(written)
                .is_some_and(|&best| best <= dear)
            {
                continue;
            }
            let (a, b) = (self.grid.at(start), self.grid.at(node));
            let (x, y) = (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1));
            let room = Rect::new(x - wide / 2.0, y - tall / 2.0, wide, tall);
            if !self.grid.clear(room) || self.passed(from, room) {
                continue;
            }
            self.reach(written, from, dear);
        }
    }

    /// The cheapest way from one of `from` to one of `to`: its states from the first to the last.
    fn run(
        &mut self,
        from: &[Port],
        to: &BTreeMap<usize, Port>,
    ) -> Option<(Vec<usize>, Port, Port)> {
        // The first stretch out of a thing has to hold a head.
        let short: BTreeSet<(usize, usize)> = from
            .iter()
            .filter(|p| !self.grid.roomy(p))
            .map(|p| (p.node, p.out))
            .collect();
        for port in from {
            let start = state(port.node, port.out, 0);
            let cost = self.room.cost.get_mut(start)?;
            *cost = 0;
            self.room.touched.push(start);
            self.room.queue.push(Reverse((0, 0, start)));
        }
        let mut looked = 0_usize;
        while let Some(Reverse((_, cost, at))) = self.room.queue.pop() {
            if self.room.cost.get(at).is_some_and(|&c| c < cost) {
                continue;
            }
            looked = looked.saturating_add(1);
            if looked > self.grid.marks.len().saturating_mul(PATIENCE) {
                break;
            }
            let (node, way, written) = parts(at);
            let arrived = self.words.is_none() || written != 0;
            if let Some(&end) = to.get(&node)
                && arrived
                && back(end.out) != way ^ 1
                && (back(end.out) == way || self.grid.free(node) && self.grid.roomy(&end))
            {
                let mut states = vec![at];
                let mut now = at;
                while let Some(&before) = self.room.came.get(now)
                    && before != usize::MAX
                    && states.len() < self.room.cost.len()
                {
                    states.push(before);
                    now = before;
                }
                states.reverse();
                let first = states.first().map(|&s| parts(s))?;
                let start = *from
                    .iter()
                    .find(|p| p.node == first.0 && p.out == first.1)?;
                if start.node != end.node || start.out != end.out {
                    return Some((states, start, end));
                }
            }
            let cramped = written == 0 && short.contains(&(node, way));
            for turn in 0..4 {
                if turn == back(way) || (turn != way && (cramped || !self.grid.free(node))) {
                    continue;
                }
                let Some(next) = self.grid.next(node, turn) else {
                    continue;
                };
                if !self.grid.open(next, turn) {
                    continue;
                }
                let crossing = !self.grid.free(next);
                let (nx, ny) = self.grid.at(next);
                let through = self.grid.foreign.iter().any(|r| r.holds((nx, ny)));
                let dear = cost
                    .saturating_add(if through { FOREIGN } else { 1 })
                    .saturating_add(if turn == way { 0 } else { TURN })
                    .saturating_add(if crossing { CROSS } else { 0 });
                self.reach(state(next, turn, written), at, dear);
            }
            self.stretch(at, cost);
        }
        None
    }
}

impl Grid {
    /// Lays one arrow and marks its tracks and words as taken.
    fn lay(
        &mut self,
        from: &[Port],
        to: &[Port],
        words: Option<[(f64, f64); 2]>,
        haste: u32,
        room: &mut Room,
    ) -> Option<(Laid, Trace)> {
        let ends: BTreeMap<usize, Port> = to.iter().map(|p| (p.node, *p)).collect();
        let goal = to
            .iter()
            .map(|p| {
                let (x, y) = self.at(p.node);
                Rect::new(x, y, 0.0, 0.0)
            })
            .reduce(Rect::union)?;
        let states = self.marks.len().saturating_mul(PER_NODE);
        room.wipe(states);
        let mut search = Search {
            grid: self,
            words,
            room,
            goal,
            haste,
        };
        let (states, start, end) = search.run(from, &ends)?;
        Some(self.take(&states, start, end, words))
    }

    /// An arrow from a thing back to itself, round one of its corners: out of one side and in
    /// by the next, so that it is seen as a loop and not as two lines side by side.
    fn lay_loop(
        &mut self,
        ports: &[Port],
        rect: Rect,
        words: Option<[(f64, f64); 2]>,
        room: &mut Room,
    ) -> Option<(Laid, Trace)> {
        // Not from right at a corner: the two ends would all but meet round it.
        let near = |a: f64, b: f64, x: f64| (x - a).abs().min((x - b).abs()) < LOOP_WIDE * 0.7;
        let ports: Vec<Port> = ports
            .iter()
            .filter(|p| {
                if level(p.out) {
                    !near(rect.y, rect.bottom(), p.edge.1)
                } else {
                    !near(rect.x, rect.right(), p.edge.0)
                }
            })
            .copied()
            .collect();
        (0..4).find_map(|side| {
            let from: Vec<Port> = ports.iter().filter(|p| p.out == side).copied().collect();
            let to: Vec<Port> = ports
                .iter()
                .filter(|p| level(p.out) != level(side))
                .copied()
                .collect();
            // Short, and easily spoiled by hurrying: a loop is looked for with care.
            self.lay(&from, &to, words, 1, room)
        })
    }

    fn take(
        &mut self,
        states: &[usize],
        start: Port,
        end: Port,
        words: Option<[(f64, f64); 2]>,
    ) -> (Laid, Trace) {
        // The nodes passed, with the way of the step that reached each, and the words' stretch.
        let mut nodes: Vec<(usize, usize)> = vec![(start.node, start.out)];
        let mut stretch = None;
        let mut narrow = false;
        for pair in states.windows(2) {
            let [a, b] = pair else { continue };
            let ((from, _, before), (to, way, after)) = (parts(*a), parts(*b));
            if before == 0 && after != 0 {
                stretch = Some((self.at(from), self.at(to)));
                narrow = after == 2;
            }
            let mut node = from;
            for _ in 0..self.marks.len() {
                if node == to {
                    break;
                }
                let Some(next) = self.next(node, way) else {
                    break;
                };
                node = next;
                nodes.push((node, way));
            }
        }
        let mut path = vec![start.edge];
        let mut trace = Trace::default();
        let last = back(end.out);
        for (i, &(node, way)) in nodes.iter().enumerate() {
            let onward = nodes.get(i.saturating_add(1)).map_or(last, |n| n.1);
            let flag = if level(way) { LEVEL } else { UPRIGHT };
            let other = if level(onward) { LEVEL } else { UPRIGHT };
            let corner = if onward == way { 0 } else { CORNER };
            trace.marks.push((node, flag | other | corner));
            // The track beside a line is shut to lines that run the same way: 32 px apart.
            let level_way = level(way);
            let side = if level_way { [2, 3] } else { [0, 1] };
            for by in side.into_iter().filter(|_| self.spaced) {
                if let Some(next) = self.next(node, by) {
                    let shut = if level_way { NO_LEVEL } else { NO_UPRIGHT };
                    trace.marks.push((next, shut));
                }
            }
            if onward != way {
                path.push(self.at(node));
            }
        }
        path.push(end.edge);
        if let (Some((a, b)), Some(words)) = (stretch, words) {
            let (wide, tall) = words.get(usize::from(narrow)).copied().unwrap_or_default();
            let middle = (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1));
            let rect = Rect::new(middle.0 - wide / 2.0, middle.1 - tall / 2.0, wide, tall);
            trace.words = Some(rect);
            path = with_middle(&path, middle);
        }
        self.apply(&trace);
        (Laid { path, narrow }, trace)
    }

    /// Marks an arrow that stays as it is: no other runs within a track of it, turns on it or
    /// goes through its words.
    fn keep(&mut self, kept: &Kept) {
        for pair in kept.path.windows(2) {
            let [a, b] = pair else { continue };
            let across = (b.0 - a.0).abs() >= (b.1 - a.1).abs();
            let flag = if across { LEVEL } else { UPRIGHT };
            let long = (b.0 - a.0).hypot(b.1 - a.1);
            for i in (0..2_000_u32).take_while(|&i| f64::from(i) * TRACK / 2.0 <= long) {
                let at = (f64::from(i) * TRACK / 2.0 / long.max(1.0)).min(1.0);
                let (x, y) = ((b.0 - a.0).mul_add(at, a.0), (b.1 - a.1).mul_add(at, a.1));
                let near = APART - 1.0;
                self.mark_over(Rect::new(x - near, y - near, near * 2.0, near * 2.0), flag);
            }
        }
        // Nothing turns or passes at its ends or where it turns.
        for corner in turns_of(&kept.path) {
            self.mark_over(
                Rect::new(
                    corner.0 - CORNERED,
                    corner.1 - CORNERED,
                    CORNERED * 2.0,
                    CORNERED * 2.0,
                ),
                CORNER,
            );
        }
        if let Some(rect) = kept.words {
            self.written.push(rect);
            self.shut(rect.grown(AIR));
            self.wordless(rect);
        }
    }

    fn apply(&mut self, trace: &Trace) {
        for &(node, flags) in &trace.marks {
            if let Some(mark) = self.marks.get_mut(node) {
                *mark |= flags;
            }
        }
        if let Some(rect) = trace.words {
            self.written.push(rect);
            self.shut(rect.grown(AIR));
            self.wordless(rect);
        }
    }
}

/// The same way with `middle`, a point on it, as the middle of its points: the page writes an
/// arrow's words there.
fn with_middle(path: &[Point], middle: Point) -> Vec<Point> {
    let on = |a: Point, b: Point| {
        let within = |p: f64, q: f64, r: f64| r >= p.min(q) - 0.5 && r <= p.max(q) + 0.5;
        within(a.0, b.0, middle.0) && within(a.1, b.1, middle.1)
    };
    let Some(part) = path
        .windows(2)
        .position(|w| matches!(w, [a, b] if on(*a, *b)))
    else {
        return path.to_vec();
    };
    let (Some(&a), Some(&b)) = (path.get(part), path.get(part.saturating_add(1))) else {
        return path.to_vec();
    };
    let reach = |p: Point| (p.0 - middle.0).hypot(p.1 - middle.1);
    let mut half = reach(a).min(reach(b)) / 2.0;
    // At an end of the arrow, what is left of the stretch has to hold its head.
    if part == 0 {
        half = half.min(reach(a) - HEAD_ROOM);
    }
    if part.saturating_add(2) == path.len() {
        half = half.min(reach(b) - HEAD_ROOM);
    }
    around(path, part, middle, half.max(1.0))
}

fn rect_of(placed: &Placed, end: End) -> Rect {
    match end {
        End::Node(n) => placed.parts.get(n),
        End::Area(a) => placed.frames.get(a),
    }
    .copied()
    .unwrap_or_default()
}

/// What no line and no words may be on, whatever arrow it is.
fn shut_to_all(placed: &Placed, solid: &Solid, clear: f64) -> Vec<Rect> {
    let mut closed: Vec<Rect> = Vec::new();
    for (n, part) in placed.parts.iter().enumerate() {
        closed.push(with_stack(solid, n, *part).grown(clear));
        if solid.numbers.get(n).is_some_and(Option::is_some) {
            closed.push(count_at(*part).grown(AIR));
        }
    }
    closed.extend(solid.theirs.iter().map(|r| r.grown(clear)));
    for (frame, name) in placed.frames.iter().zip(&solid.names) {
        closed.push(name_at(*frame, name).grown(AIR));
    }
    closed
}

/// A part with the copies of its stack.
fn with_stack(solid: &Solid, n: usize, rect: Rect) -> Rect {
    if solid.stacked.get(n) == Some(&true) {
        Rect::new(
            rect.x,
            rect.y - STACK,
            rect.width + STACK,
            rect.height + STACK,
        )
    } else {
        rect
    }
}

impl Grid {
    /// Lays one of the arrows asked for, between the things it joins as they stand.
    fn lay_wanted(
        &mut self,
        input: &Input,
        placed: &Placed,
        solid: &Solid,
        arrow: &Wanted,
        room: &mut Room,
    ) -> Option<(Laid, Trace)> {
        let ports = |one: End, other: End| {
            let inward = matches!(one, End::Area(_)) && input.chain(other).contains(&one);
            let round = matches!(one, End::Node(n) if solid.rounded.get(n) == Some(&true));
            self.ports(
                rect_of(placed, one),
                full_of(placed, solid, one),
                inward,
                round,
            )
        };
        let (from, to) = (ports(arrow.from, arrow.to), ports(arrow.to, arrow.from));
        let chains = [input.chain(arrow.from), input.chain(arrow.to)];
        self.foreign = placed
            .frames
            .iter()
            .enumerate()
            .filter(|(area, _)| {
                chains
                    .iter()
                    .all(|chain| !chain.contains(&End::Area(*area)))
            })
            .map(|(_, frame)| frame.grown(-3.0))
            .collect();
        if arrow.from == arrow.to {
            self.lay_loop(&from, rect_of(placed, arrow.from), arrow.words, room)
        } else {
            self.lay(&from, &to, arrow.words, HASTE, room)
        }
    }
}

/// A thing with the copies of its stack, if it is a part.
fn full_of(placed: &Placed, solid: &Solid, end: End) -> Rect {
    let rect = rect_of(placed, end);
    match end {
        End::Node(n) => with_stack(solid, n, rect),
        End::Area(_) => rect,
    }
}

/// The arrows on tracks, as the parts stand. `Err` names one that could not be laid.
fn lay_all(
    input: &Input,
    placed: &Placed,
    solid: &Solid,
    wanted: &[Wanted],
    stay: &[Option<Kept>],
    (rip_ups, spaced): (usize, bool),
) -> Result<Vec<Laid>, usize> {
    let closed = shut_to_all(placed, solid, if spaced { CLEAR } else { LEAST_CLEAR });
    let all = placed
        .parts
        .iter()
        .chain(&placed.frames)
        .copied()
        .reduce(Rect::union)
        .unwrap_or_default();
    // Short arrows first: they have the least choice.
    let far = |w: &Wanted| {
        let (a, b) = (
            rect_of(placed, w.from).centre(),
            rect_of(placed, w.to).centre(),
        );
        (a.0 - b.0).abs() + (a.1 - b.1).abs()
    };
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by(|&a, &b| {
        let of = |i: usize| wanted.get(i).map_or(0.0, far);
        of(a).total_cmp(&of(b))
    });
    let Some(mut bare) = Grid::new(all, closed) else {
        return Err(0);
    };
    bare.spaced = spaced;
    // Lines cross the edges of areas, but don't run beside them; words don't lie on them.
    for frame in &placed.frames {
        bare.beside(*frame);
        for edge in borders(*frame) {
            bare.wordless(edge);
        }
    }
    for kept in stay.iter().flatten() {
        bare.keep(kept);
    }
    let mut grid = bare.clone();
    let mut room = Room::default();
    let mut found: Vec<Option<(Laid, Trace)>> = Vec::new();
    found.resize_with(wanted.len(), || None);
    let drawn = |i: &usize| stay.get(*i).is_some_and(Option::is_some);
    let mut waiting: VecDeque<usize> = order.into_iter().filter(|i| !drawn(i)).collect();
    let mut taken_up = vec![0_usize; wanted.len()];
    let mut left = rip_ups;
    while let Some(i) = waiting.pop_front() {
        let Some(arrow) = wanted.get(i) else { continue };
        let laid = grid.lay_wanted(input, placed, solid, arrow, &mut room);
        if let Some(laid) = laid {
            if let Some(slot) = found.get_mut(i) {
                *slot = Some(laid);
            }
            continue;
        }
        // It found no way. What runs near its ends is taken up and laid again after it, from
        // further round each time it is the same arrow.
        let Some(times) = taken_up.get_mut(i).filter(|_| left > 0) else {
            return Err(i);
        };
        *times = times.saturating_add(1);
        left = left.saturating_sub(1);
        let around = count(*times).mul_add(4.0 * TRACK, CLEAR);
        let near = [arrow.from, arrow.to].map(|end| full_of(placed, solid, end).grown(around));
        let again = take_up(&mut found, &near);
        if again.is_empty() {
            return Err(i);
        }
        grid = bare.clone();
        for (_, trace) in found.iter().flatten() {
            grid.apply(trace);
        }
        for j in again.into_iter().rev() {
            waiting.push_front(j);
        }
        waiting.push_front(i);
    }
    Ok(found
        .into_iter()
        .enumerate()
        .map(|(i, slot)| {
            stay.get(i).and_then(Option::as_ref).map_or_else(
                || slot.map(|(laid, _)| laid).unwrap_or_default(),
                |kept| Laid {
                    path: kept.path.clone(),
                    narrow: false,
                },
            )
        })
        .collect())
}

/// Takes up every arrow that runs through one of `near`, and says which.
fn take_up(found: &mut [Option<(Laid, Trace)>], near: &[Rect]) -> Vec<usize> {
    let mut taken = Vec::new();
    for (i, slot) in found.iter_mut().enumerate() {
        let close = slot
            .as_ref()
            .is_some_and(|(laid, _)| near.iter().any(|r| r.crossed(&laid.path)));
        if close {
            *slot = None;
            taken.push(i);
        }
    }
    taken
}

/// Moves everything beyond `at` one cell further, across or down.
pub(super) fn open_cells(placed: &mut Placed, across: bool, at: f64) {
    for rect in placed.parts.iter_mut().chain(&mut placed.frames) {
        let (x, y) = rect.centre();
        if across && x > at {
            rect.x += CELL.0;
        } else if !across && y > at {
            rect.y += CELL.1;
        }
    }
}

pub(super) fn frame_again(input: &Input, placed: &mut Placed) {
    let known: Vec<Option<Rect>> = placed.parts.iter().copied().map(Some).collect();
    let empty: Vec<Option<Rect>> = placed.frames.iter().copied().map(Some).collect();
    placed.frames = keep::frames(input, &known, &empty)
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect();
}

/// Opens cells between parts that stand closer than any two may.
fn part_from_part(input: &Input, placed: &mut Placed) {
    for _ in 0..ROUNDS.saturating_mul(2) {
        let grown = |r: Rect| r.grown(SHAPE_GAP / 2.0);
        let close = placed.parts.iter().enumerate().find_map(|(i, &a)| {
            let near = grown(a);
            placed
                .parts
                .iter()
                .enumerate()
                .skip(i.saturating_add(1))
                .find(|&(_, &b)| near.shared(grown(b)) > 0.0)
                .map(|(_, &b)| (a, b))
        });
        let Some((a, b)) = close else { break };
        let ((ax, ay), (bx, by)) = (a.centre(), b.centre());
        let across = (ax - bx).abs() / CELL.0 >= (ay - by).abs() / CELL.1;
        let at = if across {
            ax.min(bx) + 1.0
        } else {
            ay.min(by) + 1.0
        };
        open_cells(placed, across, at);
        frame_again(input, placed);
    }
}

/// Lays only the arrows that have no `stay`, round those that do, moving nothing.
pub(super) fn lay_round(
    input: &Input,
    placed: &Placed,
    solid: &Solid,
    wanted: &[Wanted],
    stay: &[Option<Kept>],
) -> Option<Vec<Laid>> {
    // With the room that is wished for, else with the least.
    [true, false]
        .into_iter()
        .find_map(|spaced| lay_all(input, placed, solid, wanted, stay, (RIP_UPS, spaced)).ok())
}

/// Lays every arrow on tracks, making room where there is too little: first between the ends of
/// the arrow that found none, then everywhere. `None` if it still can't be done, with the parts
/// left as they were.
pub(super) fn lay(
    input: &Input,
    placed: &mut Placed,
    solid: &Solid,
    wanted: &[Wanted],
    may_grow: bool,
) -> Option<Vec<Laid>> {
    // With the room that is wished for, else with the least.
    [true, false]
        .into_iter()
        .find_map(|spaced| lay_spaced(input, placed, solid, wanted, may_grow, spaced))
}

fn lay_spaced(
    input: &Input,
    placed: &mut Placed,
    solid: &Solid,
    wanted: &[Wanted],
    may_grow: bool,
    spaced: bool,
) -> Option<Vec<Laid>> {
    let mut now = placed.clone();
    if may_grow {
        part_from_part(input, &mut now);
    }
    for round in 0..ROUNDS {
        let result = lay_all(input, &now, solid, wanted, &[], (RIP_UPS, spaced));
        let lost = match result {
            Ok(found) => {
                *placed = now;
                return Some(found);
            }
            Err(lost) => lost,
        };
        if !may_grow {
            break;
        }
        let across = round % 2 == 0;
        if round < ROUNDS / 2 {
            let Some(arrow) = wanted.get(lost) else { break };
            let (a, b) = (
                rect_of(&now, arrow.from).centre(),
                rect_of(&now, arrow.to).centre(),
            );
            let at = if across {
                f64::midpoint(a.0, b.0) - 1.0
            } else {
                f64::midpoint(a.1, b.1) - 1.0
            };
            open_cells(&mut now, across, at);
        } else {
            // A channel more between every column or row, the far ones first.
            let mut lines: Vec<f64> = now
                .parts
                .iter()
                .map(|r| if across { r.centre().0 } else { r.centre().1 })
                .collect();
            lines.sort_by(f64::total_cmp);
            lines.dedup_by(|a, b| (*a - *b).abs() < 40.0);
            for &line in lines.iter().skip(1).rev() {
                open_cells(&mut now, across, line - 40.0);
            }
        }
        frame_again(input, &mut now);
    }
    None
}
