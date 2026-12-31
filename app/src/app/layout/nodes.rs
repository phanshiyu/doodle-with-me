//! Flowcharts, state diagrams and tables: parts in areas with ways between them.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::arrange::{Answer, Question};
use crate::domain::page::{Colour, Head, Kind};
use crate::scene::{CELL, Cell, Cells, Point, Rect, ThingKind, path_of, pixel};

use super::areas::{self, Variant};
use super::doc::{Body, Doc, Edge, Graph, Node, NodeShape};
use super::elk;
use super::fold;
use super::geometry::{FONT, count, letters, room, step, wrap};
use super::graph::{self, End, Frame, Input, Link, Part, Placed};
use super::keep::{self, Kept};
use super::piece::{self, Names, Piece};
use super::promises::{self, AIR, STACK, borders, count_at};
use super::route::{self, Minding};
use super::score::{self, Score};
use super::snap;
use super::tidy;
use super::tracks::{self, Laid, Solid, Wanted};

/// The size of the lines of a table.
const ROW_FONT: u16 = 16;
const ROW: f64 = 22.0;

/// The most letters to a line of the words on an arrow, so that they fit between two cells.
const ARROW_WORDS: usize = 12;
/// The same where columns stand close and words have to be narrow.
const NARROW_WORDS: usize = 8;

/// Where things were when a diagram is changed, by key.
#[derive(Debug, Default)]
pub(crate) struct Was {
    pub(crate) rects: BTreeMap<String, Rect>,
    /// The person's own things.
    pub(crate) theirs: Vec<Rect>,
    /// Where parts have been put by cell, which the layout does not change.
    pub(crate) pins: BTreeMap<String, Rect>,
    /// The row of each part of a graph folded into rows, by key.
    pub(crate) rows: BTreeMap<String, usize>,
    /// The arrows whose ends are where the plan had them, by key.
    pub(crate) ways: BTreeMap<String, Way>,
    /// How ELK would set all of it out from nothing, if it was asked.
    pub(crate) set_out: Option<Answer>,
}

/// An arrow as it was: its points, and its words in lines.
#[derive(Debug, Clone)]
pub(crate) struct Way {
    pub(crate) path: Vec<Point>,
    pub(crate) label: String,
}

/// The places a plan itself fixes, by key.
pub(super) fn fixed(doc: &Doc) -> Vec<(String, Rect)> {
    let (Body::Flow(graph) | Body::State(graph) | Body::Tables(graph)) = &doc.body else {
        return Vec::new();
    };
    graph
        .nodes
        .iter()
        .filter_map(|node| {
            let cells = Cells::read(node.at.as_deref()?)?;
            Some((node_key(&node.id), cells.spot(size(node))))
        })
        .collect()
}

fn words_of(node: &Node) -> String {
    // Shapes with room to spare round their words take shorter lines, to stay within a cell.
    let most = match node.shape {
        NodeShape::Queue | NodeShape::Cloud | NodeShape::Storage => 14,
        _ => 18,
    };
    wrap(&node.label, most)
}

/// How large a node has to be for its words.
fn size(node: &Node) -> (f64, f64) {
    let (w, h) = room(&words_of(node), FONT);
    if !node.rows.is_empty() {
        let widest = node
            .rows
            .iter()
            .map(|r| room(r, ROW_FONT).0)
            .fold(w, f64::max);
        let height = ROW.mul_add(count(node.rows.len()), 56.0);
        return (step((widest + 32.0).max(170.0)), height);
    }
    let (width, height) = match node.shape {
        NodeShape::Service | NodeShape::Rounded => ((w + 36.0).max(140.0), (h + 30.0).max(60.0)),
        NodeShape::Stadium => ((w + 48.0).max(120.0), (h + 24.0).max(52.0)),
        NodeShape::Database => ((w + 36.0).max(130.0), (h + 56.0).max(96.0)),
        NodeShape::Queue => ((w + 76.0).max(170.0), (h + 32.0).max(64.0)),
        NodeShape::Cache => ((w + 48.0).max(140.0), (h + 40.0).max(70.0)),
        NodeShape::Storage => ((w + 56.0).max(130.0), (h + 52.0).max(90.0)),
        NodeShape::Cloud => (
            w.mul_add(1.15, 48.0).max(170.0),
            h.mul_add(1.4, 60.0).max(100.0),
        ),
        NodeShape::Person => ((w + 16.0).max(90.0), h + 76.0),
        NodeShape::Phone => ((w + 34.0).max(110.0), (h + 90.0).max(150.0)),
        NodeShape::Browser => ((w + 40.0).max(180.0), (h + 64.0).max(110.0)),
        NodeShape::Circle => (w.mul_add(1.25, 28.0).max(90.0), (h + 54.0).max(90.0)),
        NodeShape::Decision => (
            w.mul_add(1.55, 44.0).max(150.0),
            h.mul_add(2.0, 40.0).max(90.0),
        ),
        NodeShape::Text => return (w + 8.0, h),
        NodeShape::Start => return (28.0, 28.0),
        NodeShape::End => return (34.0, 34.0),
    };
    (step(width), step(height))
}

/// The size of each node. Those that stand side by side as copies of one another, in the same
/// area with the same shape and the same things before and after, are all as large as the
/// largest. A node outside any area has its own size.
const fn keeps_its_size(shape: NodeShape) -> bool {
    matches!(shape, NodeShape::Start | NodeShape::End | NodeShape::Text)
}

fn sizes(graph: &Graph, was: &Was) -> Vec<(f64, f64)> {
    let across = graph.direction.across();
    let mut sizes = alike_sizes(graph);
    for (node, size) in graph.nodes.iter().zip(&mut sizes) {
        // A part that is on the board keeps its size: a new arrow does not make it grow.
        if was.rects.contains_key(&node_key(&node.id)) {
            continue;
        }
        // Dots and words stay as they are.
        if keeps_its_size(node.shape) {
            continue;
        }
        let leaving = graph
            .edges
            .iter()
            .filter(|e| e.from == node.id && e.to != node.id)
            .count();
        let arriving = graph
            .edges
            .iter()
            .filter(|e| e.to == node.id && e.from != node.id)
            .count();
        // The arrows on one side are 32 px apart where the side is long enough for that: those
        // that leave on one side and those that arrive on the other.
        let rounded = matches!(
            node.shape,
            NodeShape::Cloud | NodeShape::Circle | NodeShape::Decision | NodeShape::Person
        );
        // Up to four on a side stand 32 px apart. More than that go on two sides, 24 px apart.
        let most = leaving.max(arriving);
        let (ports, apart) = if most <= 4 {
            (most.saturating_sub(1), PORT_APART)
        } else {
            (most.div_ceil(2).saturating_sub(1), PORT_LEAST)
        };
        let need = step(count(ports).mul_add(apart, 12.0) * if rounded { 1.5 } else { 1.0 });
        if across {
            size.1 = size.1.max(need);
        } else {
            size.0 = size.0.max(need);
        }
    }
    sizes
}

/// How far apart the arrows on one side of a thing stand, where the side is long enough.
const PORT_APART: f64 = 32.0;
/// As little as they stand apart on a side that has to take many.
const PORT_LEAST: f64 = 24.0;

fn alike_sizes(graph: &Graph) -> Vec<(f64, f64)> {
    let alike = |node: &Node| {
        let mut before: Vec<&str> = Vec::new();
        let mut after: Vec<&str> = Vec::new();
        for edge in &graph.edges {
            if edge.to == node.id {
                before.push(&edge.from);
            }
            if edge.from == node.id {
                after.push(&edge.to);
            }
        }
        before.sort_unstable();
        after.sort_unstable();
        // An area is what shows they belong together.
        node.area
            .is_some()
            .then_some((node.area, node.shape, before, after))
    };
    let kinds: Vec<_> = graph.nodes.iter().map(alike).collect();
    let own: Vec<(f64, f64)> = graph.nodes.iter().map(size).collect();
    kinds
        .iter()
        .zip(&own)
        .map(|(kind, &size)| {
            if kind.is_none() {
                return size;
            }
            kinds
                .iter()
                .zip(&own)
                .filter(|(other, _)| *other == kind)
                .fold(size, |all, (_, s)| (all.0.max(s.0), all.1.max(s.1)))
        })
        .collect()
}

const fn kind_of(shape: NodeShape) -> Kind {
    match shape {
        NodeShape::Circle | NodeShape::Start | NodeShape::End => Kind::Circle,
        NodeShape::Decision => Kind::Diamond,
        NodeShape::Text => Kind::Text,
        _ => Kind::Box,
    }
}

/// What an arrow with words has to show of itself on top of them, so that its line and head are
/// seen, with a stack at either end.
pub(super) const LINE_SHOWS: f64 = 48.0;

/// The most letters on a line of one arrow's words: fewer where the two things it joins would
/// stand as neighbours with too little room between them.
fn letters_for(edge: &Edge, wide: (f64, f64), most: usize) -> usize {
    let room_between = CELL.0 - f64::midpoint(wide.0, wide.1);
    if room(&wrap(&edge.label, most), FONT).0 + LINE_SHOWS > room_between {
        most.min(NARROW_WORDS)
    } else {
        most
    }
}

/// The room an edge's words need.
fn edge_room(edge: &Edge, most: usize) -> (f64, f64) {
    if edge.label.is_empty() {
        return (0.0, 0.0);
    }
    let (w, h) = room(&wrap(&edge.label, most), FONT);
    (w + 16.0, h + 8.0)
}

fn input(graph: &Graph, most: usize, countable: bool, was: &Was) -> Input {
    let index = |id: &str| {
        graph
            .nodes
            .iter()
            .position(|n| n.id == id)
            .map(End::Node)
            .or_else(|| graph.areas.iter().position(|a| a.id == id).map(End::Area))
    };
    let sizes = sizes(graph, was);
    let width = |end: Option<End>| match end {
        Some(End::Node(n)) => sizes.get(n).map_or(0.0, |s| s.0),
        _ => 0.0,
    };
    Input {
        most,
        countable,
        across: graph.direction.across(),
        backwards: matches!(
            graph.direction,
            super::doc::Direction::Up | super::doc::Direction::Left
        ),
        parts: graph
            .nodes
            .iter()
            .zip(&sizes)
            .map(|(node, &(width, height))| Part {
                width,
                height,
                area: node.area,
                still: keeps_its_size(node.shape),
                counted: node.count.is_some(),
            })
            .collect(),
        frames: graph
            .areas
            .iter()
            .map(|area| Frame {
                parent: area.parent,
                title: room(&area.title, FONT).0,
                across: area.direction.map(super::doc::Direction::across),
            })
            .collect(),
        links: graph
            .edges
            .iter()
            .filter_map(|edge| {
                Some(Link {
                    from: index(&edge.from)?,
                    to: index(&edge.to)?,
                    words: edge_room(
                        edge,
                        if countable {
                            let wide = (width(index(&edge.from)), width(index(&edge.to)));
                            letters_for(edge, wide, most)
                        } else {
                            most
                        },
                    ),
                    back: takes_from_queue(graph, edge),
                })
            })
            .collect(),
    }
}

/// What ELK is asked about a diagram, if it is of a kind with parts and arrows and none of its
/// parts has a cell of its own.
pub(super) fn question(doc: &Doc) -> Option<Question> {
    let (graph, countable) = match &doc.body {
        Body::Flow(graph) => (graph, true),
        Body::State(graph) | Body::Tables(graph) => (graph, false),
        _ => return None,
    };
    if graph.edges.is_empty() || !fixed(doc).is_empty() {
        return None;
    }
    let input = input(graph, ARROW_WORDS, countable, &Was::default());
    Some(elk::question(&input))
}

/// The diagram as ELK set it out, if it did.
fn set_out(graph: &Graph, origin: Point, was: &Was, countable: bool) -> Option<Built> {
    let input = input(graph, ARROW_WORDS, countable, was);
    let (placed, mut laid) = elk::read(&input, was.set_out.as_ref()?, |i, at| {
        let link = input.links.get(i);
        let before = input.links.iter().take(i);
        round(
            at,
            before
                .filter(|l| link.is_some_and(|link| l.from == link.from && l.to == link.to))
                .count(),
        )
    })?;
    // To the cell nearest the origin, the arrows with their parts.
    let first = placed.parts.first().copied()?;
    let placed = at_origin(placed, origin);
    let now = placed.parts.first().copied()?;
    for arrow in &mut laid {
        for point in &mut arrow.path {
            *point = (point.0 + now.x - first.x, point.1 + now.y - first.y);
        }
    }
    Some(built(graph, &input, &placed, was, Some(&laid)))
}

/// Of our own layout and ELK's, the one to take: no faults first, then fewer tangles, as long as
/// it isn't shown much smaller.
fn better(ours: Built, theirs: Built, countable: bool) -> Built {
    let faults = |made: &Built| weight(&breaks(made, countable));
    let (our_faults, their_faults) = (faults(&ours), faults(&theirs));
    let (our_score, their_score) = (score_of(&ours), score_of(&theirs));
    if their_faults > our_faults {
        return ours;
    }
    if their_faults < our_faults || their_score.clearer_than(&our_score) {
        theirs
    } else {
        ours
    }
}

/// Where a way from a thing back to itself goes: out of its right side and in again. The `nth`
/// loop of one thing stands round the ones before it, 32 px outside them.
fn round(rect: Rect, nth: usize) -> Vec<Point> {
    let (x, y) = (rect.right() + 6.0, rect.centre().1);
    let more = count(nth) * 32.0;
    let out = x + 44.0 + more;
    vec![
        (x, y - 14.0 - more),
        (out, y - 14.0 - more),
        (out, y + 18.0 + more),
        (x, y + 18.0 + more),
    ]
}

/// Where the page writes an arrow's words: in the middle of the points of its way.
pub(crate) fn words_at(way: &[Point], label: &str) -> Rect {
    let count = way.len();
    let at = |i: usize| way.get(i).copied().unwrap_or_default();
    let ((left, top), (right, bottom)) = (at(count.saturating_sub(1) / 2), at(count / 2));
    let (width, height) = room(label, FONT);
    Rect::new(
        f64::midpoint(left, right) - width / 2.0,
        f64::midpoint(top, bottom) - height / 2.0,
        width,
        height,
    )
}

/// Puts the words of an arrow on a part of its way that is clear: the page writes them in the
/// middle of the list of points, so points are added until that part is in the middle.
pub(super) fn labelled(
    path: &[Point],
    words: (f64, f64),
    taken: &[Rect],
    lines: &[Rect],
    later: &[Rect],
) -> (Vec<Point>, Rect) {
    let parts: Vec<(Point, Point)> = path
        .windows(2)
        .filter_map(|w| match w {
            [a, b] => Some((*a, *b)),
            _ => None,
        })
        .collect();
    let middle = |(a, b): (Point, Point), at: f64| {
        ((b.0 - a.0).mul_add(at, a.0), (b.1 - a.1).mul_add(at, a.1))
    };
    let rect = |(x, y): Point| Rect::new(x - words.0 / 2.0, y - words.1 / 2.0, words.0, words.1);
    let long = |(a, b): (Point, Point)| (b.0 - a.0).hypot(b.1 - a.1);
    let mut best: Option<(f64, usize, f64)> = None;
    for (i, &part) in parts.iter().enumerate() {
        for at in [
            0.5_f64, 0.46, 0.54, 0.42, 0.58, 0.35, 0.65, 0.28, 0.72, 0.22, 0.78, 0.15, 0.85, 0.08,
            0.92,
        ] {
            let spot = rect(middle(part, at));
            // Lying on anything at all is far worse than any way of being clear of it.
            // A part under the words is far worse than a line or an area's edge.
            let covered = |those: &[Rect]| those.iter().map(|t| t.shared(spot)).sum::<f64>();
            let under = covered(taken).mul_add(100.0, covered(lines));
            // Where something may come later is only kept clear of when that costs nothing.
            let on = if under > 0.0 {
                10_000.0 + under
            } else {
                covered(later) / 100.0
            };
            let short = (words.0.min(words.1) + 10.0 - long(part)).max(0.0);
            let off_centre = (count(i) - (count(parts.len()) - 1.0) / 2.0).abs();
            let score = (at - 0.5)
                .abs()
                .mul_add(8.0, short.mul_add(20.0, off_centre.mul_add(3.0, on)));
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, i, at));
            }
        }
    }
    let Some((_, chosen, at)) = best else {
        return (
            path.to_vec(),
            rect(path.first().copied().unwrap_or_default()),
        );
    };
    let Some(&part) = parts.get(chosen) else {
        return (path.to_vec(), rect((0.0, 0.0)));
    };
    let centre = middle(part, at);
    let whole = long(part);
    let mut half = at.min(1.0 - at).min(0.2) * whole;
    // At an end of the arrow, what is left of the stretch has to hold its head.
    if chosen == 0 {
        half = half.min(at.mul_add(whole, -promises::HEAD_ROOM));
    }
    if chosen.saturating_add(1) == parts.len() {
        half = half.min((1.0 - at).mul_add(whole, -promises::HEAD_ROOM));
    }
    (
        promises::around(path, chosen, centre, half.max(1.0)),
        rect(centre),
    )
}

/// The places kept from before.
fn kept(graph: &Graph, was: &Was) -> Kept {
    Kept {
        parts: graph
            .nodes
            .iter()
            .map(|n| was.rects.get(&node_key(&n.id)).copied())
            .collect(),
        frames: graph
            .areas
            .iter()
            .map(|a| was.rects.get(&area_key(&a.id)).copied())
            .collect(),
        theirs: was.theirs.clone(),
    }
}

impl Kept {
    fn any(&self) -> bool {
        self.parts.iter().chain(&self.frames).any(Option::is_some)
    }
}

fn places(graph: &Graph, input: &Input, origin: Point, was: &Was, variant: Variant) -> Placed {
    let kept = kept(graph, was);
    let mut placed = if kept.any() {
        let mut placed = keep::arrange(input, &kept);
        if !was.rows.is_empty() {
            let known: Vec<Option<usize>> = graph
                .nodes
                .iter()
                .map(|n| was.rows.get(&node_key(&n.id)).copied())
                .collect();
            placed.rows = fold::rows_of(input, &placed.parts, &known);
        }
        placed
    } else {
        fresh(input, origin, variant)
    };
    if !was.pins.is_empty() {
        for (rect, node) in placed.parts.iter_mut().zip(&graph.nodes) {
            if let Some(pin) = was.pins.get(&node_key(&node.id)) {
                *rect = *pin;
            }
        }
        let parts: Vec<Option<Rect>> = placed.parts.iter().copied().map(Some).collect();
        let areas = keep::frames(input, &parts, &kept.frames);
        placed.frames = areas.into_iter().map(Option::unwrap_or_default).collect();
    }
    placed
}

/// A graph laid out from nothing, in cells from the one nearest the origin.
fn fresh(input: &Input, origin: Point, variant: Variant) -> Placed {
    let placed = if input.frames.is_empty() {
        layered(input)
    } else {
        areas::arrange(input, variant)
    };
    at_origin(placed, origin)
}

/// A graph without areas, laid out in layers and put on the grid from zero.
fn layered(input: &Input) -> Placed {
    let mut placed = graph::arrange(input);
    snap::snap(input, &mut placed);
    placed
}

/// A layout from zero, moved to the cell nearest the origin.
fn at_origin(mut placed: Placed, origin: Point) -> Placed {
    let corner = Cell::of((origin.0 + 50.0, origin.1 + 45.0)).rect();
    for rect in placed.parts.iter_mut().chain(&mut placed.frames) {
        rect.x = (rect.x + corner.x).round();
        rect.y = (rect.y + corner.y).round();
    }
    placed
}

pub(super) fn node_key(id: &str) -> String {
    format!("node:{id}")
}

pub(super) fn area_key(id: &str) -> String {
    format!("area:{id}")
}

fn node_piece(graph: &Graph, node: &Node, rect: Rect, names: &mut Names) -> Piece {
    let words = words_of(node);
    let area = node.area.and_then(|a| graph.areas.get(a));
    let wanted = match node.shape {
        NodeShape::Start => "start".to_owned(),
        NodeShape::End => "end".to_owned(),
        _ if node.label.is_empty() => node.id.clone(),
        // What it is called is its first line; the rest is detail.
        _ => node.label.lines().next().unwrap_or_default().to_owned(),
    };
    let colour = node.colour.unwrap_or_else(|| node.shape.colour());
    let mut mark = piece::boxed(kind_of(node.shape), rect, &words, colour);
    mark.form = node.shape.form();
    mark.count.clone_from(&node.count);
    if !node.rows.is_empty() {
        mark.titled = true;
        mark.rows.clone_from(&node.rows);
    }
    let mut piece = Piece::new(node_key(&node.id), names.take(&wanted), mark);
    piece.aliases = vec![node.id.clone()];
    piece.holder = area.map(|a| area_key(&a.id));
    piece.needs = piece.holder.iter().cloned().collect();
    piece
}

/// What the way between two ends must not cross, and what it had better not.
fn obstacles(
    input: &Input,
    placed: &Placed,
    (from, to): (End, End),
    theirs: &[Rect],
) -> (Vec<Rect>, Vec<Rect>) {
    let mut solid: Vec<Rect> = (0..input.parts.len())
        .filter(|&n| {
            let chain = input.chain(End::Node(n));
            !chain.contains(&from) && !chain.contains(&to)
        })
        .filter_map(|n| placed.parts.get(n).copied())
        .collect();
    solid.extend_from_slice(theirs);
    // Areas that neither end is in.
    let held = [input.chain(from), input.chain(to)];
    let soft = (0..input.frames.len())
        .filter(|&area| held.iter().all(|chain| !chain.contains(&End::Area(area))))
        .filter_map(|area| placed.frames.get(area).copied())
        .collect();
    (solid, soft)
}

/// Every way between two things, each round what it doesn't join.
fn edge_pieces(
    graph: &Graph,
    input: &Input,
    placed: &Placed,
    pieces: &BTreeMap<End, Piece>,
    was: &Was,
    names: &mut Names,
) -> Vec<Piece> {
    let joined = joined(graph, placed);
    let mut routes = if graph.areas.is_empty() {
        straight_ways(graph, input, placed, &joined, was)
    } else {
        lane_ways(input, placed, &joined, was)
    };
    let straight = routes.clone();
    route::side_by_side(&mut routes);
    // Setting arrows side by side must not push one into a part.
    for (way, before) in routes.iter_mut().zip(straight) {
        let met = |path: &[Point]| {
            placed
                .parts
                .iter()
                .filter(|p| p.grown(-4.0).crossed(path))
                .count()
        };
        if met(way) > met(&before) {
            *way = before;
        }
    }
    let (mut taken, later) = in_the_way(input, placed);
    // And off the other arrows.
    let drawn: Vec<Vec<Rect>> = routes.iter().map(|way| strips(way)).collect();
    let mut seen: BTreeMap<(End, End), u32> = BTreeMap::new();
    let mut made = Vec::new();
    for (i, ((edge, from, to), way)) in joined.into_iter().zip(routes).enumerate() {
        let (Some(one), Some(other)) = (pieces.get(&from), pieces.get(&to)) else {
            continue;
        };
        let pair = if from <= to { (from, to) } else { (to, from) };
        let nth = seen.entry(pair).or_insert(0);
        *nth = nth.saturating_add(1);
        // Only an arrow along a row has its words and its line in the same short stretch.
        let (a, b) = (end_rect(placed, from), end_rect(placed, to));
        let level = (a.centre().1 - b.centre().1).abs() < 1.0;
        let most = if level && input.countable {
            letters_for(edge, (a.width, b.width), input.most)
        } else {
            input.most
        };
        let way = if edge.label.is_empty() {
            way
        } else {
            let off: Vec<Rect> = drawn
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != i)
                .flat_map(|(_, strips)| strips.iter().copied())
                .collect();
            let (way, words) = labelled(&way, edge_room(edge, most), &taken, &off, &later);
            taken.push(words);
            way
        };
        let words = wrap(&edge.label, most);
        made.push(arrow_piece(
            edge,
            &way,
            words,
            (one, other),
            (from, to),
            *nth,
            names,
        ));
    }
    made
}

/// The arrows as laid on tracks.
fn laid_pieces(
    graph: &Graph,
    placed: &Placed,
    pieces: &BTreeMap<End, Piece>,
    laid: &[Laid],
    names: &mut Names,
) -> Vec<Piece> {
    let mut seen: BTreeMap<(End, End), u32> = BTreeMap::new();
    joined(graph, placed)
        .into_iter()
        .zip(laid)
        .filter_map(|((edge, from, to), laid)| {
            let (one, other) = (pieces.get(&from)?, pieces.get(&to)?);
            let pair = if from <= to { (from, to) } else { (to, from) };
            let nth = seen.entry(pair).or_insert(0);
            *nth = nth.saturating_add(1);
            let most = if laid.narrow {
                NARROW_WORDS
            } else {
                ARROW_WORDS
            };
            let words = wrap(&edge.label, most);
            let ends = (from, to);
            Some(arrow_piece(
                edge,
                &laid.path,
                words,
                (one, other),
                ends,
                *nth,
                names,
            ))
        })
        .collect()
}

fn arrow_piece(
    edge: &Edge,
    way: &[Point],
    words: String,
    (one, other): (&Piece, &Piece),
    (from, to): (End, End),
    nth: u32,
    names: &mut Names,
) -> Piece {
    let mut mark = piece::path(Kind::Arrow, way, Colour::Plain);
    mark.label = words;
    mark.dashed = edge.dashed;
    mark.tail = Some(edge.tail);
    mark.head = Some(edge.head);
    let arrow = format!("{} -> {}", one.name, other.name);
    let mut drawn = Piece::new(edge_key(edge, nth), names.take(&arrow), mark);
    if !edge.label.is_empty() && letters(&edge.label) > 1 {
        drawn.aliases.push(edge.label.clone());
    }
    drawn.aliases.push(format!("{}->{}", edge.from, edge.to));
    drawn
        .aliases
        .push(format!("{} to {}", one.name, other.name));
    drawn.ends = Some([one.key.clone(), other.key.clone()]);
    drawn.needs = vec![one.key.clone(), other.key.clone()];
    drawn.tied = from != to;
    drawn
}

/// What the words of arrows must keep off: the parts, the numbers of stacks, and the edges and
/// names of areas. And what they had better keep off: where the stack of a part and its number
/// would be, as a count may be given later.
fn in_the_way(input: &Input, placed: &Placed) -> (Vec<Rect>, Vec<Rect>) {
    let mut taken: Vec<Rect> = placed.parts.iter().map(|r| r.grown(AIR)).collect();
    for (at, part) in placed.parts.iter().zip(&input.parts) {
        if part.counted {
            taken.push(count_at(*at));
        }
    }
    for (frame, named) in placed.frames.iter().zip(&input.frames) {
        taken.extend(lines_of(*frame, named.title));
    }
    let later = placed
        .parts
        .iter()
        .filter(|_| input.countable)
        .flat_map(|p| {
            let stack = Rect::new(p.x, p.y - STACK, p.width + STACK, p.height + STACK);
            [stack, count_at(*p)]
        })
        .collect();
    (taken, later)
}

/// A way as thin strips, one for each of its parts.
fn strips(way: &[Point]) -> Vec<Rect> {
    way.windows(2)
        .filter_map(Rect::around)
        .map(|r| r.grown(AIR))
        .collect()
}

/// What words must keep off round an area: its four edges and its name.
pub(super) fn lines_of(area: Rect, title: f64) -> [Rect; 5] {
    let [top, bottom, left, right] = borders(area);
    let name = Rect::new(area.x + (area.width - title) / 2.0, area.y, title, 40.0);
    [top, bottom, left, right, name]
}

fn end_rect(placed: &Placed, end: End) -> Rect {
    match end {
        End::Node(n) => placed.parts.get(n).copied(),
        End::Area(a) => placed.frames.get(a).copied(),
    }
    .unwrap_or_default()
}

/// How many arrows before the `i`th are loops on the same thing.
fn loops_before(edges: &[(&Edge, End, End)], i: usize) -> usize {
    let Some(&(_, from, to)) = edges.get(i) else {
        return 0;
    };
    edges
        .iter()
        .take(i)
        .filter(|&&(_, a, b)| a == from && b == to)
        .count()
}

/// The ways of a graph without areas: straight where that is clear, round what is in the way.
fn straight_ways(
    graph: &Graph,
    input: &Input,
    placed: &Placed,
    edges: &[(&Edge, End, End)],
    was: &Was,
) -> Vec<Vec<Point>> {
    let thing = |end: End| match end {
        End::Node(n) => graph
            .nodes
            .get(n)
            .map_or(ThingKind::Box, |n| kind_of(n.shape).into()),
        End::Area(_) => ThingKind::Box,
    };
    let mut used: Vec<(Point, Point)> = Vec::new();
    let mut seen: BTreeSet<(End, End)> = BTreeSet::new();
    edges
        .iter()
        .enumerate()
        .map(|(i, &(_, from, to))| {
            let (a, b) = (end_rect(placed, from), end_rect(placed, to));
            let twin = !seen.insert(if from <= to { (from, to) } else { (to, from) });
            let way = if from == to {
                round(a, loops_before(edges, i))
            } else {
                let (solid, mut soft) = obstacles(input, placed, (from, to), &was.theirs);
                // Where the number of a stack would be, as a count may be given later.
                if input.countable {
                    soft.extend(placed.parts.iter().map(|at| count_at(*at)));
                }
                between_rows(input, placed, (from, to), &solid, &soft, &used).unwrap_or_else(|| {
                    route::route_minding(
                        route::End {
                            rect: a,
                            kind: thing(from),
                        },
                        route::End {
                            rect: b,
                            kind: thing(to),
                        },
                        Minding {
                            solid: &solid,
                            soft: &soft,
                            used: &used,
                            foreign: &[],
                        },
                        twin,
                    )
                })
            };
            used.extend(way.windows(2).filter_map(|w| match w {
                [a, b] => Some((*a, *b)),
                _ => None,
            }));
            way
        })
        .collect()
}

/// The way of an arrow from one row of a folded graph to another: level and upright, through the
/// free room between them. `None` when the two are in one row, or no such way is clear.
fn between_rows(
    input: &Input,
    placed: &Placed,
    (from, to): (End, End),
    solid: &[Rect],
    soft: &[Rect],
    used: &[(Point, Point)],
) -> Option<Vec<Point>> {
    let (End::Node(one), End::Node(other)) = (from, to) else {
        return None;
    };
    let (&first, &last) = (placed.rows.get(one)?, placed.rows.get(other)?);
    if first == last {
        return None;
    }
    // Whether another arrow passes between these rows too.
    let row = |end: End| match end {
        End::Node(n) => placed.rows.get(n).copied(),
        End::Area(_) => None,
    };
    let passing = input.links.iter().filter(|l| {
        row(l.from)
            .zip(row(l.to))
            .is_some_and(|(a, b)| a.min(b) <= first.min(last) && a.max(b) > first.min(last))
    });
    if let Some(way) = fold::wrap_way(input, placed, (one, other), passing.count() > 1) {
        return Some(way);
    }
    let (a, b) = (end_rect(placed, from), end_rect(placed, to));
    let (leaving, entering) = fold::faces(a, b, input.across)?;
    let mut all = solid.to_vec();
    all.extend([a, b]);
    route::lanes(
        (a, b),
        (route::port(a, leaving, 0, 1), leaving),
        (route::port(b, entering, 0, 1), entering),
        Minding {
            solid: &all,
            soft,
            used,
            foreign: &[],
        },
    )
}

/// The ends on each side of each thing: where the other end lies along that side, which arrow
/// it is, and whether this is where it starts.
type Ports = BTreeMap<(End, route::Face), Vec<(i32, usize, bool)>>;

/// The ways of a graph with areas: square cornered, leaving and entering by the sides that face
/// each other, the arrows on one side spread along it in the order of where they go.
fn lane_ways(
    input: &Input,
    placed: &Placed,
    edges: &[(&Edge, End, End)],
    was: &Was,
) -> Vec<Vec<Point>> {
    let sides: Vec<(route::Face, route::Face)> = edges
        .iter()
        .map(|&(_, from, to)| {
            route::faces(end_rect(placed, from), end_rect(placed, to), input.across)
        })
        .collect();
    // Every end of an arrow: the thing and side it is on, and where its other end is along it.
    let mut ports: Ports = BTreeMap::new();
    for (i, (&(_, from, to), &(leaving, entering))) in edges.iter().zip(&sides).enumerate() {
        for (end, face, other, start) in [(from, leaving, to, true), (to, entering, from, false)] {
            let (x, y) = end_rect(placed, other).centre();
            let along = if matches!(face, route::Face::Left | route::Face::Right) {
                y
            } else {
                x
            };
            ports
                .entry((end, face))
                .or_default()
                .push((pixel(along), i, start));
        }
    }
    let mut at: BTreeMap<(usize, bool), Point> = BTreeMap::new();
    for ((end, face), mut list) in ports {
        list.sort_unstable();
        let of = list.len();
        for (slot, (_, edge, start)) in list.into_iter().enumerate() {
            at.insert(
                (edge, start),
                route::port(end_rect(placed, end), face, slot, of),
            );
        }
    }
    let way = |i: usize, used: &[(Point, Point)]| -> Option<Vec<Point>> {
        let (&(_, from, to), &(leaving, entering)) = (edges.get(i)?, sides.get(i)?);
        let (a, b) = (end_rect(placed, from), end_rect(placed, to));
        if from == to {
            return Some(round(a, loops_before(edges, i)));
        }
        let (mut solid, mut soft) = obstacles(input, placed, (from, to), &was.theirs);
        let foreign = soft.clone();
        let open = solid.clone();
        solid.extend([a, b]);
        soft.extend(placed.frames.iter().flat_map(|f| borders(*f)));
        // Where the number of a stack would be, as a count may be given later.
        if input.countable {
            soft.extend(placed.parts.iter().map(|at| count_at(*at)));
        }
        let minding = Minding {
            solid: &solid,
            soft: &soft,
            used,
            foreign: &foreign,
        };
        let square = route::lanes(
            (a, b),
            (at.get(&(i, true)).copied().unwrap_or_default(), leaving),
            (at.get(&(i, false)).copied().unwrap_or_default(), entering),
            minding,
        );
        // Where no square way gets through, any clear way will do.
        Some(square.unwrap_or_else(|| {
            let end = |rect| route::End {
                rect,
                kind: ThingKind::Box,
            };
            let minding = Minding {
                solid: &open,
                soft: &soft,
                used,
                foreign: &foreign,
            };
            route::route_minding(end(a), end(b), minding, false)
        }))
    };
    let parts_of = |path: &[Point]| -> Vec<(Point, Point)> {
        path.windows(2)
            .filter_map(|w| match w {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
            .collect()
    };
    let mut used: Vec<(Point, Point)> = Vec::new();
    let mut routes: Vec<Vec<Point>> = Vec::new();
    for i in 0..edges.len() {
        let found = way(i, &used).unwrap_or_default();
        used.extend(parts_of(&found));
        routes.push(found);
    }
    // Once more, each knowing all the others: an arrow laid early could not keep out of the way
    // of one laid after it.
    for i in 0..edges.len() {
        let others: Vec<(Point, Point)> = routes
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != i)
            .flat_map(|(_, path)| parts_of(path))
            .collect();
        if let (Some(found), Some(slot)) = (way(i, &others), routes.get_mut(i)) {
            *slot = found;
        }
    }
    routes
}

/// The order things would be told in: the order of the arrows as written, each end before its
/// arrow, then whatever no arrow touches.
fn told(mut nodes: BTreeMap<String, Piece>, edges: Vec<Piece>, rest: Vec<String>) -> Vec<Piece> {
    let mut order: Vec<Piece> = Vec::new();
    let mut done: BTreeSet<String> = BTreeSet::new();
    let areas: BTreeMap<String, Piece> = nodes
        .iter()
        .filter(|(key, _)| key.starts_with("area:"))
        .map(|(key, piece)| (key.clone(), piece.clone()))
        .collect();
    let mut take = |key: &str, order: &mut Vec<Piece>, nodes: &mut BTreeMap<String, Piece>| {
        let mut wanted = vec![key.to_owned()];
        let mut at = key.to_owned();
        while let Some(holder) = nodes
            .get(&at)
            .or_else(|| areas.get(&at))
            .and_then(|p| p.holder.clone())
        {
            if wanted.contains(&holder) {
                break;
            }
            wanted.push(holder.clone());
            at = holder;
        }
        for key in wanted.into_iter().rev() {
            if done.insert(key.clone())
                && let Some(piece) = nodes.remove(&key)
            {
                order.push(piece);
            }
        }
    };
    for edge in edges {
        for end in edge.needs.clone() {
            take(&end, &mut order, &mut nodes);
        }
        order.push(edge);
    }
    for key in rest {
        take(&key, &mut order, &mut nodes);
    }
    order
}

/// A graph's parts and arrows as laid out one way, and the order to show them in.
struct Built {
    nodes: BTreeMap<String, Piece>,
    edges: Vec<Piece>,
    keys: Vec<String>,
    placed: Placed,
}

/// The arrows of a graph whose two ends are both there.
fn joined<'a>(graph: &'a Graph, placed: &Placed) -> Vec<(&'a Edge, End, End)> {
    let index = |id: &str| {
        let node = graph.nodes.iter().position(|n| n.id == id);
        node.map(End::Node)
            .or_else(|| graph.areas.iter().position(|a| a.id == id).map(End::Area))
    };
    let there = |end: End| match end {
        End::Node(n) => placed.parts.get(n).is_some(),
        End::Area(a) => placed.frames.get(a).is_some(),
    };
    graph
        .edges
        .iter()
        .filter_map(|edge| {
            let (from, to) = (index(&edge.from)?, index(&edge.to)?);
            (there(from) && there(to)).then_some((edge, from, to))
        })
        .collect()
}

fn built(graph: &Graph, input: &Input, placed: &Placed, was: &Was, laid: Option<&[Laid]>) -> Built {
    let mut names = Names::default();
    let mut by_end: BTreeMap<End, Piece> = BTreeMap::new();
    let mut keys = Vec::new();
    for (n, node) in graph.nodes.iter().enumerate() {
        let Some(&rect) = placed.parts.get(n) else {
            continue;
        };
        let mut piece = node_piece(graph, node, rect, &mut names);
        piece.row = placed.rows.get(n).copied();
        keys.push(piece.key.clone());
        by_end.insert(End::Node(n), piece);
    }
    for (a, area) in graph.areas.iter().enumerate() {
        let Some(&rect) = placed.frames.get(a) else {
            continue;
        };
        let mut mark = piece::boxed(Kind::Box, rect, &area.title, Colour::Plain);
        mark.titled = true;
        mark.dashed = true;
        let wanted = if area.title.is_empty() {
            &area.id
        } else {
            &area.title
        };
        let mut piece = Piece::new(area_key(&area.id), names.take(wanted), mark);
        piece.aliases = vec![area.id.clone()];
        piece.holder = area
            .parent
            .and_then(|p| graph.areas.get(p))
            .map(|p| area_key(&p.id));
        piece.needs = piece.holder.iter().cloned().collect();
        keys.push(piece.key.clone());
        by_end.insert(End::Area(a), piece);
    }
    let edges = match laid {
        Some(laid) => laid_pieces(graph, placed, &by_end, laid, &mut names),
        None => edge_pieces(graph, input, placed, &by_end, was, &mut names),
    };
    let nodes = by_end.into_values().map(|p| (p.key.clone(), p)).collect();
    Built {
        nodes,
        edges,
        keys,
        placed: placed.clone(),
    }
}

/// The ways of setting out a graph with areas that are worth comparing: folded at each of the
/// first few columns or not, and for a small one also with areas stacked and ties the other way.
fn variants(parts: usize) -> Vec<Variant> {
    let small = parts <= 30;
    let mut found = Vec::new();
    for fold in 0..=if parts <= 45 { 3 } else { 0 } {
        for stack in [false, true] {
            for flip in [false, true] {
                for tight in [false, true] {
                    if small || !(stack || flip) {
                        found.push(Variant {
                            fold,
                            stack,
                            flip,
                            tight,
                        });
                    }
                }
            }
        }
    }
    found
}

pub(super) fn pieces(graph: &Graph, origin: Point, was: &Was, countable: bool) -> Vec<Piece> {
    let lay = |variant: Variant| {
        let most = if variant.tight {
            NARROW_WORDS
        } else {
            ARROW_WORDS
        };
        let input = input(graph, most, countable, was);
        let placed = places(graph, &input, origin, was, variant);
        built(graph, &input, &placed, was, None)
    };
    let plain = graph.areas.is_empty() || kept(graph, was).any() || !was.pins.is_empty();
    let chosen = if plain {
        lay(Variant::default())
    } else {
        let tried: Vec<(Variant, Built, Score)> = variants(graph.nodes.len())
            .into_iter()
            .map(|variant| {
                let made = lay(variant);
                let score = score::of(made.nodes.values().chain(&made.edges));
                (variant, made, score)
            })
            .collect();
        let ranked: Vec<(bool, Score)> = tried
            .iter()
            .map(|(variant, _, score)| (variant.fold > 0 || variant.stack, *score))
            .collect();
        let best = score::best(&ranked);
        tried
            .into_iter()
            .nth(best)
            .map_or_else(|| lay(Variant::default()), |(_, made, _)| made)
    };
    let mut chosen = finished(graph, was, countable, chosen);
    if graph.areas.is_empty() && !kept(graph, was).any() && was.pins.is_empty() {
        chosen = fitted(graph, origin, was, countable, chosen);
    }
    if !kept(graph, was).any()
        && was.pins.is_empty()
        && let Some(theirs) = set_out(graph, origin, was, countable)
    {
        let theirs = mended_well(graph, was, countable, tidied(theirs, was, countable));
        chosen = better(chosen, theirs, countable);
    } else if let Some(theirs) = grown(graph, was, countable, &chosen) {
        chosen = better(chosen, theirs, countable);
    }
    told(chosen.nodes, chosen.edges, chosen.keys)
}

/// Tidied before it is judged, so that what a small move mends is not laid again, and after.
/// With many faults the arrows are laid again whatever is moved, and tidying first is waste.
fn finished(graph: &Graph, was: &Was, countable: bool, made: Built) -> Built {
    let made = if breaks(&made, countable).len() <= FEW {
        tidied(made, was, countable)
    } else {
        made
    };
    let made = kept_promises(graph, was, countable, made);
    tidied(made, was, countable)
}

fn score_of(made: &Built) -> Score {
    score::of(made.nodes.values().chain(&made.edges))
}

/// How many folded layouts of one graph are finished at most, so that a large one stays quick.
const MOST_FINISHED: usize = 4;

/// A graph without areas as it is, or folded into rows where it would be shown too small to read
/// and a folded one is better. Of those that can be read, one with the fewest rows is taken, as
/// that reads most like the plan. A folded one breaks no more promises than the open one.
fn fitted(graph: &Graph, origin: Point, was: &Was, countable: bool, open: Built) -> Built {
    let score = score_of(&open);
    if score.readable() {
        return open;
    }
    let input = input(graph, ARROW_WORDS, countable, was);
    let tried: Vec<(Placed, Score)> = fold::ways(&input, &layered(&input))
        .into_iter()
        .filter(|placed| {
            let parts = placed.parts.iter().copied().reduce(Rect::union);
            parts.is_some_and(|parts| score.could_gain(parts))
        })
        .map(|placed| {
            let placed = at_origin(placed, origin);
            let score = score_of(&built(graph, &input, &placed, was, None));
            (placed, score)
        })
        .collect();
    let allowed = breaks(&open, countable).len();
    let mut left = MOST_FINISHED;
    let mut finish =
        |candidates| built_best(graph, &input, was, (score, allowed, &mut left), candidates);
    let rows = |placed: &Placed| placed.rows.iter().max().copied().unwrap_or(0);
    let mut counts: Vec<usize> = tried
        .iter()
        .filter(|(_, score)| score.readable())
        .map(|(placed, _)| rows(placed))
        .collect();
    counts.sort_unstable();
    counts.dedup();
    for count in counts {
        let these = tried
            .iter()
            .filter(|(placed, score)| score.readable() && rows(placed) == count)
            .cloned()
            .collect();
        if let Some(made) = finish(these).filter(|made| score_of(made).readable()) {
            return made;
        }
    }
    // None can be read: the best of them all, if that is clearly larger than the open one.
    finish(tried).unwrap_or(open)
}

/// The best of some folded layouts, finished, if it is better than the open one and breaks no
/// more than it does. Finishing one may make it larger, so it is then ranked again among the
/// rest.
fn built_best(
    graph: &Graph,
    input: &Input,
    was: &Was,
    (open, allowed, left): (Score, usize, &mut usize),
    mut tried: Vec<(Placed, Score)>,
) -> Option<Built> {
    let mut done: Vec<(Built, Score)> = Vec::new();
    while *left > 0 {
        let ranked: Vec<(bool, Score)> = std::iter::once((false, open))
            .chain(done.iter().map(|(_, score)| (true, *score)))
            .chain(tried.iter().map(|(_, score)| (true, *score)))
            .collect();
        let Some(next) = score::best(&ranked)
            .checked_sub(done.len().saturating_add(1))
            .filter(|&next| next < tried.len())
        else {
            break;
        };
        let (placed, _) = tried.remove(next);
        *left = left.saturating_sub(1);
        let made = built(graph, input, &placed, was, None);
        let made = finished(graph, was, input.countable, made);
        if breaks(&made, input.countable).len() <= allowed {
            let score = score_of(&made);
            done.push((made, score));
        }
    }
    let ranked: Vec<(bool, Score)> = std::iter::once((false, open))
        .chain(done.iter().map(|(_, score)| (true, *score)))
        .collect();
    let best = score::best(&ranked).checked_sub(1)?;
    (best < done.len()).then(|| done.swap_remove(best).0)
}

fn tidied(mut made: Built, was: &Was, countable: bool) -> Built {
    let count = made.nodes.len();
    let mut all: Vec<Piece> = made.nodes.values().cloned().collect();
    all.append(&mut made.edges);
    tidy::straighten(&mut all, countable, was);
    made.edges = all.split_off(count);
    made
}

/// The most faults for which small moves are tried before anything else.
const FEW: usize = 8;

/// How often a little more room is tried for the layout as it is, before it goes on tracks.
const ROOMIER: usize = 3;

/// How much a list of broken promises weighs: a line too close to something is a small matter
/// beside an arrow through a part, which the agent answers for.
fn weight(found: &[promises::Broken]) -> usize {
    found
        .iter()
        .map(|b| if b.is_soft() { 1 } else { 100 })
        .sum()
}

/// What a layout breaks.
fn breaks(made: &Built, countable: bool) -> Vec<promises::Broken> {
    let pieces: Vec<Piece> = made.nodes.values().chain(&made.edges).cloned().collect();
    promises::broken(&pieces, countable)
}

/// The same parts with one more channel between the ends of an arrow that breaks something.
fn roomier(
    graph: &Graph,
    input: &Input,
    placed: &Placed,
    found: &[promises::Broken],
    round: usize,
) -> Option<Placed> {
    let [from, to] = found.iter().find_map(|b| b.ends.as_ref())?;
    let centre = |key: &str| {
        let node = graph.nodes.iter().position(|n| node_key(&n.id) == key);
        let area = || graph.areas.iter().position(|a| area_key(&a.id) == key);
        node.and_then(|n| placed.parts.get(n))
            .or_else(|| area().and_then(|a| placed.frames.get(a)))
            .map(|r| r.centre())
    };
    let ((ax, ay), (bx, by)) = (centre(from)?, centre(to)?);
    // Between the two where they are furthest apart, and the other way the next time.
    let across = ((ax - bx).abs() / CELL.0 >= (ay - by).abs() / CELL.1) != (round % 2 == 1);
    let at = if across {
        f64::midpoint(ax, bx) - 1.0
    } else {
        f64::midpoint(ay, by) - 1.0
    };
    let mut wider = placed.clone();
    tracks::open_cells(&mut wider, across, at);
    tracks::frame_again(input, &mut wider);
    Some(wider)
}

/// The layout with only the arrows named in a broken promise laid again, if that mends it all.
fn mended(
    graph: &Graph,
    input: &Input,
    was: &Was,
    countable: bool,
    made: &Built,
    solid: &Solid,
    wanted: &[Wanted],
) -> Option<Built> {
    let found = breaks(made, countable);
    let stay: Vec<Option<tracks::Kept>> = made
        .edges
        .iter()
        .map(|arrow| {
            let named = found.iter().any(|b| b.what.contains(&arrow.name));
            (!named).then(|| {
                let path = path_of(&arrow.mark);
                let words =
                    (!arrow.mark.label.is_empty()).then(|| words_at(&path, &arrow.mark.label));
                tracks::Kept { path, words }
            })
        })
        .collect();
    let at_fault = stay.iter().filter(|s| s.is_none()).count();
    // Mending is for a few faults: many are seldom mended this way, and trying takes time.
    let many = at_fault.saturating_mul(3) > stay.len().saturating_add(3);
    if stay.len() != wanted.len() || at_fault == 0 || many {
        return None;
    }
    let mut laid = tracks::lay_round(input, &made.placed, solid, wanted, &stay)?;
    // What stayed keeps its words as they were.
    for ((arrow, kept), laid) in made.edges.iter().zip(&stay).zip(&mut laid) {
        laid.narrow =
            kept.is_some() && arrow.mark.label.lines().all(|l| letters(l) <= NARROW_WORDS);
    }
    let again = built(graph, input, &made.placed, was, Some(&laid));
    breaks(&again, countable).is_empty().then_some(again)
}

/// What arrows on tracks keep off.
fn solid(graph: &Graph, was: &Was, countable: bool, placed: &Placed) -> Solid {
    Solid {
        numbers: graph
            .nodes
            .iter()
            .zip(&placed.parts)
            .map(|(node, at)| (countable || node.count.is_some()).then(|| count_at(*at)))
            .collect(),
        stacked: graph
            .nodes
            .iter()
            .map(|n| countable || n.count.is_some())
            .collect(),
        rounded: graph
            .nodes
            .iter()
            .map(|n| {
                matches!(
                    n.shape,
                    NodeShape::Cloud
                        | NodeShape::Circle
                        | NodeShape::Decision
                        | NodeShape::Person
                        | NodeShape::Start
                        | NodeShape::End
                )
            })
            .collect(),
        names: graph.areas.iter().map(|a| a.title.clone()).collect(),
        theirs: was.theirs.clone(),
    }
}

/// The arrows to lay, and the room their words take.
fn wanted(graph: &Graph, placed: &Placed) -> Vec<Wanted> {
    joined(graph, placed)
        .into_iter()
        .map(|(edge, from, to)| {
            let words = |most| {
                let (width, height) = room(&wrap(&edge.label, most), FONT);
                (AIR.mul_add(2.0, width), AIR.mul_add(2.0, height))
            };
            Wanted {
                from,
                to,
                words: (!edge.label.is_empty()).then(|| [words(ARROW_WORDS), words(NARROW_WORDS)]),
            }
        })
        .collect()
}

/// The key of each arrow whose two ends are there.
fn edge_keys(graph: &Graph, placed: &Placed) -> Vec<String> {
    let mut seen: BTreeMap<(End, End), u32> = BTreeMap::new();
    joined(graph, placed)
        .into_iter()
        .map(|(edge, from, to)| {
            let nth = seen.entry((from.min(to), from.max(to))).or_insert(0);
            *nth = nth.saturating_add(1);
            edge_key(edge, *nth)
        })
        .collect()
}

fn edge_key(edge: &Edge, nth: u32) -> String {
    format!("edge:{}>{}#{nth}", edge.from, edge.to)
}

/// A grown diagram with every arrow left as it was whose two ends are where they were, and only
/// the others laid, round those.
fn grown(graph: &Graph, was: &Was, countable: bool, made: &Built) -> Option<Built> {
    let placed = &made.placed;
    let there = |key: &str| {
        let now = made.nodes.get(key).map(Piece::rect);
        now.is_some() && now == was.rects.get(key).copied()
    };
    let stay: Vec<Option<tracks::Kept>> = edge_keys(graph, placed)
        .iter()
        .zip(joined(graph, placed))
        .map(|(key, (edge, from, to))| {
            let way = was.ways.get(key)?;
            let end = |end: End| match end {
                End::Node(n) => graph.nodes.get(n).map(|n| node_key(&n.id)),
                End::Area(a) => graph.areas.get(a).map(|a| area_key(&a.id)),
            };
            let same = [ARROW_WORDS, NARROW_WORDS]
                .iter()
                .any(|&most| wrap(&edge.label, most) == way.label);
            (same && there(&end(from)?) && there(&end(to)?)).then(|| tracks::Kept {
                path: way.path.clone(),
                words: (!way.label.is_empty()).then(|| words_at(&way.path, &way.label)),
            })
        })
        .collect();
    if !stay.iter().any(Option::is_some) {
        return None;
    }
    let input = input(graph, ARROW_WORDS, countable, was);
    let laid = if stay.iter().all(Option::is_some) {
        stay.iter()
            .flatten()
            .map(|kept| Laid {
                path: kept.path.clone(),
                narrow: false,
            })
            .collect()
    } else {
        let (solid, wanted) = (solid(graph, was, countable, placed), wanted(graph, placed));
        tracks::lay_round(&input, placed, &solid, &wanted, &stay)?
    };
    let laid: Vec<Laid> = edge_keys(graph, placed)
        .iter()
        .zip(laid)
        .zip(&stay)
        .map(|((key, laid), kept)| {
            let label = kept.as_ref().and_then(|_| Some(&was.ways.get(key)?.label));
            let narrow = label.map_or(laid.narrow, |l| {
                l.lines().all(|line| letters(line) <= NARROW_WORDS)
            });
            Laid { narrow, ..laid }
        })
        .collect();
    let again = built(graph, &input, placed, was, Some(&laid));
    // One that stayed may be in the way of what is new, and is then laid again.
    Some(mended_well(graph, was, countable, again))
}

/// Only the arrows at fault laid again, where that helps.
fn mended_well(graph: &Graph, was: &Was, countable: bool, made: Built) -> Built {
    if breaks(&made, countable).is_empty() {
        return made;
    }
    let input = input(graph, ARROW_WORDS, countable, was);
    let (solid, wanted) = (
        solid(graph, was, countable, &made.placed),
        wanted(graph, &made.placed),
    );
    mended(graph, &input, was, countable, &made, &solid, &wanted).unwrap_or(made)
}

/// The layout as it is if it keeps every promise. Else first with a little more room, which
/// keeps its shape, and then with its arrows laid on tracks, given all the room that takes.
/// Parts that are where they were stay there.
fn kept_promises(graph: &Graph, was: &Was, countable: bool, made: Built) -> Built {
    let found = breaks(&made, countable);
    let broke = weight(&found);
    if found.is_empty() {
        return made;
    }
    let input = input(graph, ARROW_WORDS, countable, was);
    let may_grow = !kept(graph, was).any() && was.pins.is_empty();
    // A small fault is not worth another look altogether.
    if may_grow && found.len() <= ROOMIER {
        let mut wider: Option<Placed> = None;
        let mut left = found;
        for round in 0..ROOMIER {
            let now = wider.as_ref().unwrap_or(&made.placed);
            let Some(next) = roomier(graph, &input, now, &left, round) else {
                break;
            };
            let again = built(graph, &input, &next, was, None);
            wider = Some(next);
            left = breaks(&again, countable);
            if left.is_empty() {
                return again;
            }
        }
    }
    let solid = solid(graph, was, countable, &made.placed);
    let wanted = wanted(graph, &made.placed);
    // Then only the arrows at fault go on tracks, round those that are well as they are.
    if let Some(again) = mended(graph, &input, was, countable, &made, &solid, &wanted) {
        return again;
    }
    // Every arrow laid again. Where parts have to stay, they do: arrows may always move.
    let mut placed = made.placed.clone();
    let Some(laid) = tracks::lay(&input, &mut placed, &solid, &wanted, may_grow) else {
        return made;
    };
    let again = built(graph, &input, &placed, was, Some(&laid));
    if weight(&breaks(&again, countable)) < broke {
        again
    } else {
        made
    }
}

/// The most names one finding lists.
const MOST_NAMED: usize = 4;

/// Whether an arrow is a consumer pointing at the queue it takes from: against the work.
fn takes_from_queue(graph: &Graph, edge: &Edge) -> bool {
    let takes = [
        "take", "read", "consume", "pull", "poll", "get", "fetch", "listen", "receive",
    ];
    let shape = |id: &str| graph.nodes.iter().find(|n| n.id == id).map(|n| n.shape);
    let Some(verb) = edge.label.split_whitespace().next() else {
        return false;
    };
    let verb = verb.to_lowercase();
    shape(&edge.to) == Some(NodeShape::Queue)
        && shape(&edge.from).is_some_and(|s| s != NodeShape::Queue)
        && takes
            .iter()
            .any(|t| verb == *t || verb.strip_suffix('s') == Some(t))
}

/// What to say of the arrows drawn against the work of a queue.
fn taken_from_queues(graph: &Graph) -> Vec<String> {
    let first = |id: &str| {
        let node = graph.nodes.iter().find(|n| n.id == id);
        node.and_then(|n| n.label.lines().next())
            .unwrap_or(id)
            .to_owned()
    };
    graph
        .edges
        .iter()
        .filter(|edge| takes_from_queue(graph, edge))
        .map(|edge| {
            format!(
                "\"{}\" takes from the queue \"{}\": draw the arrow from the queue to it, the way \
                 the work goes",
                first(&edge.from),
                first(&edge.to)
            )
        })
        .collect()
}

/// Arrows with no words on them.
fn unsaid(graph: &Graph) -> Option<String> {
    let label = |id: &str| {
        graph
            .nodes
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.label.lines().next().unwrap_or_default().to_owned())
            .or_else(|| {
                graph
                    .areas
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| a.title.clone())
            })
            .unwrap_or_default()
    };
    let silent: Vec<String> = graph
        .edges
        .iter()
        .filter(|e| e.label.is_empty())
        .map(|e| format!("{} -> {}", label(&e.from), label(&e.to)))
        .collect();
    (!silent.is_empty()).then(|| {
        format!(
            "mild: {} of {} arrows say nothing, such as {}; give each a few words for what flows",
            silent.len(),
            graph.edges.len(),
            silent
                .iter()
                .take(MOST_NAMED)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// Parts joined to nothing, in a diagram that joins the others. Words and copies side by side in
/// an area that an arrow reaches are not alone.
fn alone(graph: &Graph) -> Vec<String> {
    if graph.edges.is_empty() {
        return Vec::new();
    }
    let joined = |id: &str| graph.edges.iter().any(|e| e.from == id || e.to == id);
    let reached = |mut area: Option<usize>| {
        for _ in 0..8 {
            let Some(found) = area.and_then(|a| graph.areas.get(a)) else {
                return false;
            };
            if joined(&found.id) {
                return true;
            }
            area = found.parent;
        }
        false
    };
    graph
        .nodes
        .iter()
        .filter(|n| n.shape != NodeShape::Text && !joined(&n.id) && !reached(n.area))
        .map(|n| {
            format!(
                "\"{}\" is joined to nothing; join it or leave it out",
                n.label.lines().next().unwrap_or_default()
            )
        })
        .collect()
}

/// What a kind of diagram says is odd about a graph.
pub(super) fn odd(graph: &Graph, tables: bool, states: bool) -> Vec<String> {
    let mut found = Vec::new();
    let out = |id: &str| graph.edges.iter().filter(|e| e.from == id).count();
    let joined = |id: &str| graph.edges.iter().any(|e| e.from == id || e.to == id);
    for node in &graph.nodes {
        if node.shape == NodeShape::Decision && out(&node.id) < 2 {
            found.push(format!(
                "the decision \"{}\" has fewer than two ways out; add the other",
                node.label
            ));
        }
        if tables && graph.nodes.len() > 1 && !joined(&node.id) {
            found.push(format!("the table \"{}\" connects to nothing", node.label));
        }
        if states && graph.nodes.len() > 1 && !joined(&node.id) {
            found.push(format!("the state \"{}\" connects to nothing", node.label));
        }
    }
    if !tables && !states {
        found.extend(taken_from_queues(graph));
        found.extend(unsaid(graph));
        found.extend(alone(graph));
    }
    for (a, area) in graph.areas.iter().enumerate() {
        let held = graph.nodes.iter().any(|n| n.area == Some(a))
            || graph.areas.iter().any(|x| x.parent == Some(a));
        if !held {
            found.push(format!("the area \"{}\" is empty", area.title));
        }
    }
    for edge in &graph.edges {
        if states && edge.head == Head::None {
            found.push("a transition has no direction".to_owned());
        }
    }
    found
}
