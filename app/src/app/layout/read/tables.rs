//! `erDiagram` and `stateDiagram-v2`, which are graphs too.

use crate::domain::page::{Colour, Head};

use super::super::doc::{Area, Edge, Graph, Node, NodeShape};
use super::flow::direction;
use super::{Line, MOST_LINKS, MOST_PARTS, Skipped, colour, label, word};

/// The most columns one table lists.
const MOST_ROWS: usize = 20;

fn node_at(graph: &mut Graph, id: &str, shape: NodeShape, area: Option<usize>) -> Option<usize> {
    if let Some(at) = graph.nodes.iter().position(|n| n.id == id) {
        return Some(at);
    }
    if graph.nodes.len() >= MOST_PARTS || id.is_empty() {
        return None;
    }
    graph.nodes.push(Node {
        id: id.to_owned(),
        label: label(id),
        shape,
        colour: None,
        area,
        rows: Vec::new(),
        count: None,
        at: None,
    });
    Some(graph.nodes.len().saturating_sub(1))
}

/// `CUSTOMER`, or `p[Person]` for a table with another name on it.
fn entity(graph: &mut Graph, text: &str) -> Option<String> {
    let text = text.trim();
    let (id, alias) = match text.split_once('[') {
        Some((id, alias)) => (id.trim(), Some(label(alias.trim_end_matches(']')))),
        None => (text, None),
    };
    let id = id.trim_matches('"');
    if id.is_empty() || id.contains(char::is_whitespace) {
        return None;
    }
    let at = node_at(graph, id, NodeShape::Service, None)?;
    if let (Some(alias), Some(node)) = (alias, graph.nodes.get_mut(at)) {
        node.label = alias;
    }
    Some(id.to_owned())
}

/// The mark for one side of a relationship, such as `}o` or `||`.
fn cardinality(mark: &str) -> Option<Head> {
    let many = mark.contains(['{', '}']);
    let optional = mark.contains('o');
    let known = mark.len() == 2 && mark.chars().all(|c| "|o{}".contains(c));
    known.then_some(match (many, optional) {
        (true, true) => Head::Many,
        (true, false) => Head::OneOrMany,
        (false, _) => Head::One,
    })
}

/// `A ||--o{ B : label`
fn relation(graph: &mut Graph, text: &str) -> Option<Edge> {
    let (ends, words) = text.split_once(':').unwrap_or((text, ""));
    let dashed = ends.contains("..");
    let at = ends.find("--").or_else(|| ends.find(".."))?;
    let (left, right) = (
        ends.get(..at)?.trim_end(),
        ends.get(at.saturating_add(2)..)?.trim_start(),
    );
    let cut = left.len().checked_sub(2)?;
    let (a, tail) = (left.get(..cut)?, left.get(cut..)?);
    let (head, b) = (right.get(..2)?, right.get(2..)?);
    let (tail, head) = (cardinality(tail)?, cardinality(head)?);
    let from = entity(graph, a)?;
    let to = entity(graph, b)?;
    Some(Edge {
        from,
        to,
        label: label(words),
        dashed,
        tail,
        head,
    })
}

/// `string name PK "what it is"`
fn column(text: &str) -> Option<String> {
    let text = text.split('"').next().unwrap_or_default();
    let mut words = text.split_whitespace();
    let (kind, name) = (words.next()?, words.next());
    let keys = label(&words.collect::<Vec<_>>().join(" ").replace(',', ""));
    let kind = label(kind);
    // Two spaces set the keys apart, so each part is tidied by itself.
    Some(match name.map(label) {
        Some(name) if keys.is_empty() => format!("{name}: {kind}"),
        Some(name) => format!("{name}: {kind}  {keys}"),
        None => kind,
    })
}

pub(super) fn entities(
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Graph {
    let mut graph = Graph {
        direction: super::super::doc::Direction::Right,
        ..Graph::default()
    };
    let mut table: Option<usize> = None;
    for line in lines {
        let text = line.text;
        if let Some(at) = table {
            if text == "}" {
                table = None;
                continue;
            }
            match (column(text), graph.nodes.get_mut(at)) {
                (Some(row), Some(node)) if node.rows.len() < MOST_ROWS => node.rows.push(row),
                _ => skipped.say(
                    line.number,
                    "a column is written as type name, then PK or FK",
                ),
            }
            continue;
        }
        let (start, rest) = word(text);
        if start == "title" {
            *title = Some(label(rest));
        } else if let Some(way) = direction(rest).filter(|_| start == "direction") {
            graph.direction = way;
        } else if let Some(name) = text.strip_suffix('{') {
            match entity(&mut graph, name) {
                Some(id) => table = graph.nodes.iter().position(|n| n.id == id),
                None => skipped.say(line.number, "a table needs a name of one word"),
            }
        } else if text.contains("--") || text.contains("..") {
            match relation(&mut graph, text) {
                Some(edge) if graph.edges.len() < MOST_LINKS => graph.edges.push(edge),
                _ => skipped.say(line.number, "a relationship is written as A ||--o{ B : has"),
            }
        } else if entity(&mut graph, text).is_none() {
            skipped.say(line.number, "this is not a table or a relationship");
        }
    }
    graph
}

#[derive(Debug, Default)]
struct States {
    graph: Graph,
    open: Vec<usize>,
}

impl States {
    /// A state by the name a line gives it. `[*]` is the start of its scope, or the end of it.
    fn state(&mut self, name: &str, leaving: bool) -> Option<String> {
        let name = name.trim();
        let area = self.open.last().copied();
        let (name, wanted) = match name.split_once(":::") {
            Some((name, word)) => (name.trim(), colour(word)),
            None => (name, None),
        };
        if name == "[*]" {
            let scope = area
                .and_then(|a| self.graph.areas.get(a))
                .map_or("", |a| a.id.as_str());
            let (id, shape) = if leaving {
                (format!("start {scope}"), NodeShape::Start)
            } else {
                (format!("end {scope}"), NodeShape::End)
            };
            let at = node_at(&mut self.graph, &id, shape, area)?;
            if let Some(node) = self.graph.nodes.get_mut(at) {
                node.label.clear();
            }
            return Some(id);
        }
        if name.is_empty() || name.contains(char::is_whitespace) {
            return None;
        }
        if self.graph.areas.iter().any(|a| a.id == name) {
            return Some(name.to_owned());
        }
        let at = node_at(&mut self.graph, name, NodeShape::Rounded, area)?;
        if let (Some(wanted), Some(node)) = (wanted, self.graph.nodes.get_mut(at)) {
            node.colour = Some(wanted);
        }
        Some(name.to_owned())
    }

    /// Gives a state words, or a shape.
    fn describe(&mut self, id: &str, words: Option<String>, shape: Option<NodeShape>) -> bool {
        let Some(id) = self.state(id, true) else {
            return false;
        };
        let Some(node) = self.graph.nodes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        if let Some(words) = words {
            node.label = words;
        }
        node.shape = shape.unwrap_or(node.shape);
        true
    }

    fn composite(&mut self, rest: &str) -> bool {
        let rest = rest.trim_end_matches('{').trim();
        let (title, id) = match rest.split_once(" as ") {
            Some((title, id)) => (label(title), id.trim()),
            None => (label(rest), rest),
        };
        if id.is_empty() || self.graph.areas.len() >= MOST_PARTS / 2 || self.open.len() >= 5 {
            return false;
        }
        self.graph.nodes.retain(|n| n.id != id);
        self.graph.areas.push(Area {
            id: id.to_owned(),
            title,
            parent: self.open.last().copied(),
            direction: None,
        });
        self.open.push(self.graph.areas.len().saturating_sub(1));
        true
    }

    fn declared(&mut self, rest: &str) -> bool {
        if rest.ends_with('{') {
            return self.composite(rest);
        }
        if let Some(quoted) = rest.strip_prefix('"') {
            let Some((words, after)) = quoted.split_once('"') else {
                return false;
            };
            let id = after.trim().strip_prefix("as ").unwrap_or_default();
            return self.describe(id, Some(label(words)), None);
        }
        let (id, kind) = word(rest);
        let shape = match kind {
            "<<choice>>" => Some(NodeShape::Decision),
            "" => None,
            _ => return false,
        };
        let words = shape.map(|_| String::new());
        self.describe(id, words, shape)
    }

    fn line(&mut self, text: &str) -> bool {
        if let Some((from, rest)) = text.split_once("-->") {
            let (to, words) = rest
                .split_once(':')
                .filter(|(to, _)| !to.ends_with("::"))
                .unwrap_or((rest, ""));
            let (Some(from), Some(to)) = (self.state(from, true), self.state(to, false)) else {
                return false;
            };
            if self.graph.edges.len() >= MOST_LINKS {
                return false;
            }
            self.graph.edges.push(Edge {
                from,
                to,
                label: label(words),
                dashed: false,
                tail: Head::None,
                head: Head::Arrow,
            });
            return true;
        }
        if let Some((id, words)) = text.split_once(':') {
            return self.describe(id, Some(label(words)), None);
        }
        self.state(text, true).is_some()
    }
}

pub(super) fn states(
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Graph {
    let mut states = States::default();
    for line in lines {
        let (start, rest) = word(line.text);
        let done = match start {
            "title" => {
                *title = Some(label(rest));
                true
            }
            "direction" => direction(rest).is_some_and(|way| {
                match states
                    .open
                    .last()
                    .and_then(|a| states.graph.areas.get_mut(*a))
                {
                    Some(area) => area.direction = Some(way),
                    None => states.graph.direction = way,
                }
                true
            }),
            "}" => states.open.pop().is_some(),
            "state" => states.declared(rest),
            "note" | "classDef" | "class" | "hide" => false,
            _ => states.line(line.text),
        };
        if !done {
            skipped.say(
                line.number,
                "this is not a state, a transition or a known line",
            );
        }
    }
    // Ends and failures read at a glance.
    for node in &mut states.graph.nodes {
        if node.colour.is_none() && node.shape == NodeShape::Rounded {
            node.colour = Some(Colour::Blue);
        }
    }
    states.graph
}
