//! `flowchart`: nodes with shapes, areas that nest, and the ways between them.

use crate::domain::page::{Colour, Head};
use crate::domain::talk::many;
use crate::scene::Cells;

use super::super::doc::{Area, Direction, Edge, Graph, Node, NodeShape};
use super::{Line, MOST_LINKS, MOST_PARTS, Skipped, colour, detailed, label, word};

pub(super) fn direction(word: &str) -> Option<Direction> {
    match word {
        "TB" | "TD" => Some(Direction::Down),
        "BT" => Some(Direction::Up),
        "LR" => Some(Direction::Right),
        "RL" => Some(Direction::Left),
        _ => None,
    }
}

/// The shape a word in `@{ shape: ... }` means.
fn shaped(word: &str) -> Option<NodeShape> {
    Some(match word {
        "service" | "rect" | "box" => NodeShape::Service,
        "rounded" => NodeShape::Rounded,
        "stadium" | "pill" => NodeShape::Stadium,
        "database" | "db" | "cyl" | "cylinder" => NodeShape::Database,
        "queue" | "das" => NodeShape::Queue,
        "cache" => NodeShape::Cache,
        "storage" | "bucket" | "disk" => NodeShape::Storage,
        "cloud" => NodeShape::Cloud,
        "person" | "user" | "actor" => NodeShape::Person,
        "phone" | "mobile" => NodeShape::Phone,
        "browser" | "web" => NodeShape::Browser,
        "circle" | "circ" => NodeShape::Circle,
        "decision" | "diam" | "diamond" => NodeShape::Decision,
        "text" => NodeShape::Text,
        _ => return None,
    })
}

/// The shape a thing's name plainly says it has, for one written as a box. Only its first line
/// counts, and a word such as queue only at its end: a "Queue worker" is a service.
fn guessed(label: &str) -> Option<NodeShape> {
    let first = label.lines().next().unwrap_or_default().to_lowercase();
    let words: Vec<&str> = first
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let by_end = match *words.last()? {
        "database" | "db" => Some(NodeShape::Database),
        "queue" => Some(NodeShape::Queue),
        "cache" => Some(NodeShape::Cache),
        "storage" | "bucket" => Some(NodeShape::Storage),
        "cdn" => Some(NodeShape::Cloud),
        "phone" => Some(NodeShape::Phone),
        "browser" => Some(NodeShape::Browser),
        "user" | "person" | "viewer" | "creator" => Some(NodeShape::Person),
        _ => None,
    };
    by_end.or_else(|| match (*words.first()?, words.len()) {
        ("postgres" | "mysql" | "cassandra" | "dynamodb", 1 | 2) => Some(NodeShape::Database),
        ("kafka" | "sqs" | "rabbitmq", 1) => Some(NodeShape::Queue),
        ("redis" | "memcached", 1 | 2) => Some(NodeShape::Cache),
        ("s3", 1 | 2) => Some(NodeShape::Storage),
        _ => None,
    })
}

/// The brackets that give a node its shape, the longer ones first.
const BRACKETS: [(&str, &str, NodeShape); 11] = [
    ("(((", ")))", NodeShape::Circle),
    ("((", "))", NodeShape::Circle),
    ("([", "])", NodeShape::Stadium),
    ("[(", ")]", NodeShape::Database),
    ("[[", "]]", NodeShape::Queue),
    ("{{", "}}", NodeShape::Cache),
    ("[/", "/]", NodeShape::Storage),
    ("[", "]", NodeShape::Service),
    ("(", ")", NodeShape::Rounded),
    ("{", "}", NodeShape::Decision),
    (">", "]", NodeShape::Service),
];

/// A node as a line names it: its id, and what the line says about it.
#[derive(Debug)]
struct Named {
    id: String,
    label: Option<String>,
    shape: Option<NodeShape>,
    colour: Option<Colour>,
    count: Option<String>,
    at: Option<String>,
}

/// An id is letters, digits and `_`, or with `-` and `.` inside it.
fn id_end(text: &str) -> usize {
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let joins = (c == '-' || c == '.')
            && at > 0
            && chars.peek().is_some_and(|(_, n)| n.is_alphanumeric() || *n == '_')
            // `a-.->b` is an arrow, not an id with a dot.
            && !text.get(at..).is_some_and(|r| r.starts_with("-."));
        if !(c.is_alphanumeric() || c == '_' || joins) {
            return at;
        }
    }
    text.len()
}

/// `shape: database, label: "Posts"` as in `id@{ ... }`.
fn properties(inside: &str, named: &mut Named) -> Result<(), &'static str> {
    let mut rest = inside;
    while !rest.trim().is_empty() {
        let Some((key, after)) = rest.split_once(':') else {
            return Err("a property is written as shape: database");
        };
        let after = after.trim_start();
        let (value, next) = if let Some(quoted) = after.strip_prefix('"') {
            let Some((value, next)) = quoted.split_once('"') else {
                return Err("a quote is not closed");
            };
            (value, next.trim_start().trim_start_matches(','))
        } else {
            after.split_once(',').unwrap_or((after, ""))
        };
        match key.trim().trim_start_matches(',').trim() {
            "shape" => {
                // Mermaid's stacked shapes: several of a thing, how many not said.
                if matches!(value.trim(), "procs" | "processes" | "st-rect" | "docs") {
                    named.shape = Some(NodeShape::Service);
                    named.count = named.count.take().or_else(|| Some("N".to_owned()));
                } else {
                    named.shape =
                        Some(shaped(value.trim()).ok_or("there is no shape of that name")?);
                }
            }
            "count" => {
                named.count = Some(many(value).ok_or("a count is a number from 2, or N")?);
            }
            "label" => named.label = Some(detailed(value)),
            "at" => {
                let cells = Cells::read(value).ok_or("at is a cell, such as C2 or C2:E4")?;
                named.at = Some(cells.name());
            }
            _ => return Err("only shape, label, count and at are known"),
        }
        rest = next;
    }
    Ok(())
}

/// Reads one node from the start of `text`, and says what is left.
fn node(text: &str) -> Result<(Named, &str), &'static str> {
    let text = text.trim_start();
    let end = id_end(text);
    let (id, mut rest) = text.split_at(end);
    if id.is_empty() {
        return Err("a node or an arrow was expected");
    }
    let mut named = Named {
        id: id.chars().take(60).collect(),
        label: None,
        shape: None,
        colour: None,
        count: None,
        at: None,
    };
    if let Some(after) = rest.strip_prefix("@{") {
        let Some((inside, next)) = after.split_once('}') else {
            return Err("@{ is not closed");
        };
        properties(inside, &mut named)?;
        rest = next;
    } else if let Some((open, close, shape)) =
        BRACKETS.iter().find(|(open, _, _)| rest.starts_with(open))
    {
        let after = rest.get(open.len()..).unwrap_or_default();
        // A quoted label may hold the closing bracket.
        let quoted = after
            .trim_start()
            .strip_prefix('"')
            .and_then(|q| q.split_once('"'));
        let (words, next) = match quoted {
            Some((words, next)) => (
                words,
                next.trim_start()
                    .strip_prefix(close)
                    .ok_or("a bracket is not closed")?,
            ),
            None => after.split_once(close).ok_or("a bracket is not closed")?,
        };
        named.label = Some(detailed(words.trim_end_matches('\\')));
        // A plain box says nothing of what it is, so its words may.
        named.shape = (*shape != NodeShape::Service).then_some(*shape);
        rest = next;
    }
    if let Some(after) = rest.strip_prefix(":::") {
        let (word, next) = after.split_at(id_end(after));
        named.colour = colour(word);
        rest = next;
    }
    Ok((named, rest))
}

#[derive(Debug)]
struct Link {
    label: String,
    dashed: bool,
    tail: Head,
    head: Head,
}

/// The arrow at the start of `text`: its line, its ends and any words on it.
fn link(text: &str) -> Option<(Link, &str)> {
    let mut rest = text.trim_start();
    let tail = if let Some(r) = rest.strip_prefix('<') {
        rest = r;
        Head::Arrow
    } else if rest.starts_with("o-") || rest.starts_with("x-") {
        rest = rest.get(1..)?;
        Head::Dot
    } else {
        Head::None
    };
    let is_line = |c: char| matches!(c, '-' | '=' | '.' | '~');
    let run = rest.find(|c| !is_line(c)).unwrap_or(rest.len());
    if run < 2 {
        return None;
    }
    let (mut line, mut after) = rest.split_at(run);
    let mut dashed = line.contains('.');
    let mut words = String::new();
    let mut head = Head::None;
    let take_head = |after: &mut &str, head: &mut Head| {
        for (mark, kind) in [(">", Head::Arrow), ("o", Head::Dot), ("x", Head::Arrow)] {
            if let Some(r) = after.strip_prefix(mark) {
                // `--o B` has a head; `-- open --> B` has words.
                if mark == ">" || r.starts_with([' ', '|']) || r.is_empty() {
                    *head = kind;
                    *after = r;
                    return true;
                }
            }
        }
        false
    };
    let headed = take_head(&mut after, &mut head);
    // `-- words -->`: two dashes, words, and the arrow proper.
    if !headed
        && (line == "--" || line == "==" || line == "-.")
        && !after.trim_start().starts_with('|')
    {
        let close: &[&str] = if dashed {
            &[".->", ".-"]
        } else if line == "==" {
            &["==>", "==="]
        } else {
            &["-->", "---"]
        };
        let found = close
            .iter()
            .filter_map(|c| after.find(c).map(|at| (at, *c)))
            .min_by_key(|(at, _)| *at);
        if let Some((at, close)) = found {
            words = label(after.get(..at).unwrap_or_default());
            line = close;
            after = after
                .get(at.saturating_add(close.len())..)
                .unwrap_or_default();
            dashed |= line.contains('.');
            if close.ends_with('>') {
                head = Head::Arrow;
            }
        }
    }
    let mut after = after.trim_start();
    if let Some(piped) = after.strip_prefix('|') {
        let (inside, next) = piped.split_once('|')?;
        words = label(inside);
        after = next;
    }
    Some((
        Link {
            label: words,
            dashed,
            tail,
            head,
        },
        after,
    ))
}

/// The nodes on one side of an arrow: one, or several joined by `&`.
fn group(text: &str) -> Result<(Vec<Named>, &str), &'static str> {
    let mut found = Vec::new();
    let mut rest = text;
    loop {
        let (named, next) = node(rest)?;
        found.push(named);
        rest = next.trim_start();
        match rest.strip_prefix('&') {
            Some(next) if found.len() < 12 => rest = next,
            _ => return Ok((found, rest)),
        }
    }
}

/// A line of nodes and arrows, as `A[One] --> B & C --> D`.
type Chain = (Vec<Vec<Named>>, Vec<Link>);

fn chain(text: &str) -> Result<Chain, &'static str> {
    let (first, mut rest) = group(text)?;
    let mut groups = vec![first];
    let mut links = Vec::new();
    while !rest.trim().is_empty() {
        let (arrow, next) = link(rest).ok_or("this is not a node, an arrow or a known line")?;
        let (more, next) = group(next)?;
        links.push(arrow);
        groups.push(more);
        rest = next;
        if links.len() > 12 {
            return Err("too many arrows on one line");
        }
    }
    Ok((groups, links))
}

#[derive(Debug, Default)]
struct Reading {
    graph: Graph,
    open: Vec<usize>,
}

impl Reading {
    fn area(&self, id: &str) -> Option<usize> {
        self.graph.areas.iter().position(|a| a.id == id)
    }

    /// Notes what a line says about a node, making it if it is new.
    fn known(&mut self, named: &Named, line: usize, skipped: &mut Skipped) {
        if self.area(&named.id).is_some() {
            return;
        }
        let inside = self.open.last().copied();
        if let Some(node) = self.graph.nodes.iter_mut().find(|n| n.id == named.id) {
            if let Some(words) = &named.label {
                node.label.clone_from(words);
            }
            node.shape = named.shape.unwrap_or(node.shape);
            node.colour = named.colour.or(node.colour);
            node.count = named.count.clone().or_else(|| node.count.take());
            node.at = named.at.clone().or_else(|| node.at.take());
            // Named inside an area later: that is where it goes.
            node.area = node.area.or(inside);
            return;
        }
        if self.graph.nodes.len() >= MOST_PARTS {
            skipped.say(line, "too many nodes; this one is left out");
            return;
        }
        self.graph.nodes.push(Node {
            id: named.id.clone(),
            label: named.label.clone().unwrap_or_else(|| label(&named.id)),
            shape: named.shape.unwrap_or_default(),
            colour: named.colour,
            area: inside,
            rows: Vec::new(),
            count: named.count.clone(),
            at: named.at.clone(),
        });
    }

    fn subgraph(&mut self, rest: &str, line: usize, skipped: &mut Skipped) {
        let (id, title) = match rest.split_once('[') {
            Some((id, title)) => (id.trim(), label(title.trim_end_matches(']'))),
            None => (rest.trim(), label(rest)),
        };
        let id = if id.is_empty() { title.as_str() } else { id }.to_owned();
        if id.is_empty() || self.graph.areas.len() >= MOST_PARTS / 2 || self.open.len() >= 5 {
            skipped.say(line, "this area has no name, or there are too many");
            return;
        }
        if let Some(known) = self.area(&id) {
            self.open.push(known);
            return;
        }
        self.graph.areas.push(Area {
            id: id.clone(),
            title,
            parent: self.open.last().copied(),
            direction: None,
        });
        self.open.push(self.graph.areas.len().saturating_sub(1));
        // A node of the same name was an arrow's end before the area was opened.
        self.graph.nodes.retain(|n| n.id != id);
    }

    fn joined(&mut self, (groups, links): Chain, line: usize, skipped: &mut Skipped) {
        for named in groups.iter().flatten() {
            self.known(named, line, skipped);
        }
        for (pair, arrow) in groups.windows(2).zip(links) {
            let [froms, tos] = pair else { continue };
            for from in froms {
                for to in tos {
                    let there = |id: &str| {
                        self.area(id).is_some() || self.graph.nodes.iter().any(|n| n.id == id)
                    };
                    if !there(&from.id) || !there(&to.id) {
                        continue;
                    }
                    if self.graph.edges.len() >= MOST_LINKS {
                        skipped.say(line, "too many arrows; this one is left out");
                        continue;
                    }
                    self.graph.edges.push(Edge {
                        from: from.id.clone(),
                        to: to.id.clone(),
                        label: arrow.label.clone(),
                        dashed: arrow.dashed,
                        tail: arrow.tail,
                        head: arrow.head,
                    });
                }
            }
        }
    }

    /// `class A,B red`
    fn class(&mut self, rest: &str) -> bool {
        let (ids, name) = word(rest);
        let Some(wanted) = colour(name) else {
            return false;
        };
        for id in ids.split(',') {
            if let Some(node) = self.graph.nodes.iter_mut().find(|n| n.id == id) {
                node.colour = Some(wanted);
            }
        }
        true
    }
}

pub(super) fn read(
    first: &str,
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Graph {
    let mut reading = Reading::default();
    reading.graph.direction = direction(first).unwrap_or_default();
    for line in lines {
        let (start, rest) = word(line.text);
        match start {
            "subgraph" => reading.subgraph(rest, line.number, skipped),
            "end" if rest.is_empty() => {
                if reading.open.pop().is_none() {
                    skipped.say(line.number, "there is no area to end here");
                }
            }
            "direction" => match (direction(rest), reading.open.last()) {
                (Some(way), Some(open)) => {
                    if let Some(area) = reading.graph.areas.get_mut(*open) {
                        area.direction = Some(way);
                    }
                }
                (Some(way), None) => reading.graph.direction = way,
                (None, _) => skipped.say(line.number, "direction is TB, BT, LR or RL"),
            },
            "title" => *title = Some(label(rest)),
            "class" if reading.class(rest) => {}
            "classDef" | "class" | "style" | "linkStyle" | "click" => skipped.say(
                line.number,
                "styles are not used; colour a node with :::red, :::blue, :::green or :::yellow",
            ),
            _ => match chain(line.text) {
                Ok(found) => reading.joined(found, line.number, skipped),
                Err(why) => skipped.say(line.number, why),
            },
        }
    }
    let mut graph = reading.graph;
    for node in &mut graph.nodes {
        if node.shape == NodeShape::Service {
            node.shape = guessed(&node.label).unwrap_or(node.shape);
        }
    }
    graph
}
