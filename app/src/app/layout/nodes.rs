//! Flowcharts, state diagrams and tables: parts in areas with ways between them.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::page::{Colour, Head, Kind};
use crate::scene::{Point, Rect, ThingKind};

use super::doc::{Edge, Graph, Node, NodeShape};
use super::geometry::{FONT, count, letters, room, step, wrap};
use super::graph::{self, End, Frame, Input, Link, Part, Placed};
use super::keep::{self, Kept};
use super::piece::{self, Names, Piece};
use super::route::{self, Minding};

/// The size of the lines of a table.
const ROW_FONT: u16 = 16;
const ROW: f64 = 22.0;

/// Where things were when a diagram is changed, by key.
#[derive(Debug, Default)]
pub(crate) struct Was {
    pub(crate) rects: BTreeMap<String, Rect>,
    /// The person's own things.
    pub(crate) theirs: Vec<Rect>,
}

fn words_of(node: &Node) -> String {
    wrap(&node.label, 18)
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
        NodeShape::Queue => ((w + 76.0).max(160.0), (h + 32.0).max(64.0)),
        NodeShape::Cache => ((w + 48.0).max(140.0), (h + 40.0).max(70.0)),
        NodeShape::Storage => ((w + 56.0).max(130.0), (h + 52.0).max(90.0)),
        NodeShape::Cloud => (
            w.mul_add(1.25, 76.0).max(170.0),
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

const fn kind_of(shape: NodeShape) -> Kind {
    match shape {
        NodeShape::Circle | NodeShape::Start | NodeShape::End => Kind::Circle,
        NodeShape::Decision => Kind::Diamond,
        NodeShape::Text => Kind::Text,
        _ => Kind::Box,
    }
}

/// The room an edge's words need.
fn edge_room(edge: &Edge) -> (f64, f64) {
    if edge.label.is_empty() {
        return (0.0, 0.0);
    }
    let (w, h) = room(&wrap(&edge.label, 18), FONT);
    (w + 16.0, h + 8.0)
}

fn input(graph: &Graph) -> Input {
    let index = |id: &str| {
        graph
            .nodes
            .iter()
            .position(|n| n.id == id)
            .map(End::Node)
            .or_else(|| graph.areas.iter().position(|a| a.id == id).map(End::Area))
    };
    Input {
        across: graph.direction.across(),
        backwards: matches!(
            graph.direction,
            super::doc::Direction::Up | super::doc::Direction::Left
        ),
        parts: graph
            .nodes
            .iter()
            .map(|node| {
                let (width, height) = size(node);
                Part {
                    width,
                    height,
                    area: node.area,
                }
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
                    words: edge_room(edge),
                })
            })
            .collect(),
    }
}

/// Where a way from a thing back to itself goes: out of its right side and in again.
fn round(rect: Rect) -> Vec<Point> {
    let (x, y) = (rect.right() + 6.0, rect.centre().1);
    let out = x + 44.0;
    vec![
        (x, y - 14.0),
        (out, y - 14.0),
        (out, y + 18.0),
        (x, y + 18.0),
    ]
}

/// Puts the words of an arrow on a part of its way that is clear: the page writes them in the
/// middle of the list of points, so points are added until that part is in the middle.
pub(super) fn labelled(path: &[Point], words: (f64, f64), taken: &[Rect]) -> (Vec<Point>, Rect) {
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
        for at in [0.5_f64, 0.35, 0.65, 0.22, 0.78] {
            let spot = rect(middle(part, at));
            let on: f64 = taken.iter().map(|t| t.shared(spot)).sum();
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
    // The points before the words and after them have to be as many as each other.
    let half = at.min(1.0 - at).min(0.2);
    let (from, to) = (middle(part, at - half), middle(part, at + half));
    let mut before: Vec<Point> = path
        .iter()
        .take(chosen.saturating_add(1))
        .copied()
        .collect();
    let mut after: Vec<Point> = path
        .iter()
        .skip(chosen.saturating_add(1))
        .copied()
        .collect();
    before.push(from);
    after.insert(0, to);
    while before.len() < after.len() {
        let extra = before.last().copied().map(|last| {
            let prior = before.iter().rev().nth(1).copied().unwrap_or(last);
            (
                f64::midpoint(last.0, prior.0),
                f64::midpoint(last.1, prior.1),
            )
        });
        let Some(extra) = extra else { break };
        before.insert(before.len().saturating_sub(1), extra);
    }
    while after.len() < before.len() {
        let first = after.first().copied().unwrap_or(centre);
        let next = after.get(1).copied().unwrap_or(first);
        after.insert(
            1.min(after.len()),
            (
                f64::midpoint(first.0, next.0),
                f64::midpoint(first.1, next.1),
            ),
        );
    }
    before.extend(after);
    (before, rect(centre))
}

fn places(graph: &Graph, input: &Input, origin: Point, was: &Was) -> Placed {
    let kept = Kept {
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
    };
    if kept.parts.iter().chain(&kept.frames).any(Option::is_some) {
        return keep::arrange(input, &kept);
    }
    let mut placed = graph::arrange(input);
    for rect in placed.parts.iter_mut().chain(&mut placed.frames) {
        rect.x = (rect.x + origin.0).round();
        rect.y = (rect.y + origin.1).round();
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
    let index = |id: &str| {
        graph
            .nodes
            .iter()
            .position(|n| n.id == id)
            .map(End::Node)
            .or_else(|| graph.areas.iter().position(|a| a.id == id).map(End::Area))
    };
    let rect_of = |end: End| match end {
        End::Node(n) => placed.parts.get(n).copied(),
        End::Area(a) => placed.frames.get(a).copied(),
    };
    let mut used: Vec<(Point, Point)> = Vec::new();
    let mut taken: Vec<Rect> = placed.parts.clone();
    let mut seen: BTreeMap<(End, End), u32> = BTreeMap::new();
    let mut made = Vec::new();
    for edge in &graph.edges {
        let (Some(from), Some(to)) = (index(&edge.from), index(&edge.to)) else {
            continue;
        };
        let (Some(a), Some(b), Some(one), Some(other)) = (
            rect_of(from),
            rect_of(to),
            pieces.get(&from),
            pieces.get(&to),
        ) else {
            continue;
        };
        let pair = if from <= to { (from, to) } else { (to, from) };
        let nth = seen.entry(pair).or_insert(0);
        *nth = nth.saturating_add(1);
        let way = if from == to {
            round(a)
        } else {
            let (solid, soft) = obstacles(input, placed, (from, to), &was.theirs);
            let thing = |end: End| match end {
                End::Node(n) => graph
                    .nodes
                    .get(n)
                    .map_or(ThingKind::Box, |n| kind_of(n.shape).into()),
                End::Area(_) => ThingKind::Box,
            };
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
                },
                *nth > 1,
            )
        };
        used.extend(way.windows(2).filter_map(|w| match w {
            [a, b] => Some((*a, *b)),
            _ => None,
        }));
        let way = if edge.label.is_empty() {
            way
        } else {
            let (way, words) = labelled(&way, edge_room(edge), &taken);
            taken.push(words);
            way
        };
        let mut mark = piece::path(Kind::Arrow, &way, Colour::Plain);
        mark.label = wrap(&edge.label, 18);
        mark.dashed = edge.dashed;
        mark.tail = Some(edge.tail);
        mark.head = Some(edge.head);
        let arrow = format!("{} -> {}", one.name, other.name);
        let mut drawn = Piece::new(
            format!("edge:{}>{}#{}", edge.from, edge.to, nth),
            names.take(&arrow),
            mark,
        );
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
        made.push(drawn);
    }
    made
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

pub(super) fn pieces(graph: &Graph, origin: Point, was: &Was) -> Vec<Piece> {
    let input = input(graph);
    let placed = places(graph, &input, origin, was);
    let mut names = Names::default();
    let mut by_end: BTreeMap<End, Piece> = BTreeMap::new();
    let mut keys = Vec::new();
    for (n, node) in graph.nodes.iter().enumerate() {
        let Some(&rect) = placed.parts.get(n) else {
            continue;
        };
        let piece = node_piece(graph, node, rect, &mut names);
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
    let edges = edge_pieces(graph, &input, &placed, &by_end, was, &mut names);
    let nodes = by_end.into_values().map(|p| (p.key.clone(), p)).collect();
    told(nodes, edges, keys)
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
