//! A diagram back in the plan language, as it is now.

use crate::domain::page::{Colour, Head};

use super::doc::{
    Body, Device, Direction, Doc, Event, Graph, List, NodeShape, NoteSide, Sequence, Timeline,
};
use super::nodes::{area_key, node_key};

/// What has become of one part since it was planned.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Now {
    /// Other words the person put on it.
    pub(crate) words: Option<String>,
    /// The person took it away.
    pub(crate) removed: bool,
    pub(crate) hidden: bool,
}

struct Out<'a> {
    text: String,
    now: &'a dyn Fn(&str) -> Now,
}

impl Out<'_> {
    /// A line for the part with this key, unless it is gone.
    fn line(&mut self, deep: usize, key: &str, line: impl FnOnce(Option<String>) -> String) {
        let now = (self.now)(key);
        if now.removed {
            return;
        }
        let note = if now.hidden { "  %% not shown yet" } else { "" };
        self.plain(deep, &format!("{}{note}", line(now.words)));
    }

    fn plain(&mut self, deep: usize, line: &str) {
        for _ in 0..deep {
            self.text.push_str("  ");
        }
        self.text.push_str(line);
        self.text.push('\n');
    }
}

const fn way(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "TB",
        Direction::Up => "BT",
        Direction::Right => "LR",
        Direction::Left => "RL",
    }
}

const fn coloured(colour: Colour) -> &'static str {
    match colour {
        Colour::Blue => ":::blue",
        Colour::Green => ":::green",
        Colour::Yellow => ":::yellow",
        Colour::Red => ":::red",
        Colour::Plain => ":::plain",
    }
}

/// Words that can stand in quotes.
fn quoted(words: &str) -> String {
    format!("\"{}\"", words.replace('"', "'").replace('\n', "<br/>"))
}

fn flow_area(out: &mut Out<'_>, graph: &Graph, area: Option<usize>, deep: usize) {
    for (n, node) in graph.nodes.iter().enumerate() {
        if node.area != area {
            continue;
        }
        let colour = node.colour.map_or("", coloured);
        let _ = n;
        out.line(deep, &node_key(&node.id), |words| {
            let label = words.unwrap_or_else(|| node.label.clone());
            if node.count.is_some() || node.at.is_some() {
                let count = node.count.as_ref().map(|c| format!(", count: {c}"));
                let at = node.at.as_ref().map(|at| format!(", at: \"{at}\""));
                return format!(
                    "{}@{{ shape: {}, label: {}{}{} }}{colour}",
                    node.id,
                    node.shape.word(),
                    quoted(&label),
                    count.unwrap_or_default(),
                    at.unwrap_or_default()
                );
            }
            match node.shape {
                NodeShape::Service if label == node.id => format!("{}{colour}", node.id),
                NodeShape::Service => format!("{}[{}]{colour}", node.id, quoted(&label)),
                shape => format!(
                    "{}@{{ shape: {}, label: {} }}{colour}",
                    node.id,
                    shape.word(),
                    quoted(&label)
                ),
            }
        });
    }
    for (a, inner) in graph.areas.iter().enumerate() {
        if inner.parent != area || deep > 6 {
            continue;
        }
        let now = (out.now)(&area_key(&inner.id));
        if now.removed {
            flow_area(out, graph, Some(a), deep);
            continue;
        }
        let title = now.words.unwrap_or_else(|| inner.title.clone());
        out.line(deep, &area_key(&inner.id), |_| {
            format!("subgraph {}[{title}]", inner.id)
        });
        if let Some(direction) = inner.direction {
            out.plain(
                deep.saturating_add(1),
                &format!("direction {}", way(direction)),
            );
        }
        flow_area(out, graph, Some(a), deep.saturating_add(1));
        out.plain(deep, "end");
    }
}

/// The edges with their keys, as `nodes` numbers them.
fn edges(graph: &Graph) -> impl Iterator<Item = (String, &super::doc::Edge)> {
    let mut seen: std::collections::BTreeMap<[&str; 2], u32> = std::collections::BTreeMap::new();
    graph.edges.iter().map(move |edge| {
        let mut pair = [edge.from.as_str(), edge.to.as_str()];
        pair.sort_unstable();
        let nth = seen.entry(pair).or_insert(0);
        *nth = nth.saturating_add(1);
        (format!("edge:{}>{}#{nth}", edge.from, edge.to), edge)
    })
}

fn flow(out: &mut Out<'_>, graph: &Graph) {
    flow_area(out, graph, None, 1);
    for (key, edge) in edges(graph) {
        out.line(1, &key, |words| {
            let label = words.unwrap_or_else(|| edge.label.clone());
            let tail = match edge.tail {
                Head::Arrow => "<",
                Head::Dot => "o",
                _ => "",
            };
            let line = match (edge.dashed, edge.head) {
                (false, Head::None) => "---",
                (false, Head::Dot) => "--o",
                (false, _) => "-->",
                (true, Head::None) => "-.-",
                (true, _) => "-.->",
            };
            let words = if label.is_empty() {
                String::new()
            } else {
                format!("|{}|", label.replace('|', "/"))
            };
            format!("{} {tail}{line}{words} {}", edge.from, edge.to)
        });
    }
}

fn states(out: &mut Out<'_>, graph: &Graph, area: Option<usize>, deep: usize) {
    let name = |id: &str| {
        if id.starts_with("start ") || id.starts_with("end ") {
            "[*]".to_owned()
        } else {
            id.to_owned()
        }
    };
    for node in graph.nodes.iter().filter(|n| n.area == area) {
        if matches!(node.shape, NodeShape::Start | NodeShape::End) {
            continue;
        }
        out.line(deep, &node_key(&node.id), |words| {
            let label = words.unwrap_or_else(|| node.label.clone());
            if node.shape == NodeShape::Decision {
                format!("state {} <<choice>>", node.id)
            } else if label == node.id {
                node.id.clone()
            } else {
                format!("state {} as {}", quoted(&label), node.id)
            }
        });
    }
    for (a, inner) in graph.areas.iter().enumerate() {
        if inner.parent == area && deep <= 6 {
            out.line(deep, &area_key(&inner.id), |words| {
                let title = words.unwrap_or_else(|| inner.title.clone());
                format!("state {} as {} {{", quoted(&title), inner.id)
            });
            states(out, graph, Some(a), deep.saturating_add(1));
            out.plain(deep, "}");
        }
    }
    for (key, edge) in edges(graph) {
        // A transition is written where its ends are.
        let inside = graph
            .nodes
            .iter()
            .find(|n| n.id == edge.from)
            .and_then(|n| n.area);
        if inside != area {
            continue;
        }
        out.line(deep, &key, |words| {
            let label = words.unwrap_or_else(|| edge.label.clone());
            let words = if label.is_empty() {
                String::new()
            } else {
                format!(": {label}")
            };
            format!("{} --> {}{words}", name(&edge.from), name(&edge.to))
        });
    }
}

const fn end_mark(head: Head, left: bool) -> &'static str {
    match (head, left) {
        (Head::Many, true) => "}o",
        (Head::Many, false) => "o{",
        (Head::OneOrMany, true) => "}|",
        (Head::OneOrMany, false) => "|{",
        _ => "||",
    }
}

fn tables(out: &mut Out<'_>, graph: &Graph) {
    for node in &graph.nodes {
        out.line(1, &node_key(&node.id), |words| {
            let name = words.map_or_else(String::new, |w| format!("[{}]", quoted(&w)));
            let name = if name.is_empty() && node.label != node.id {
                format!("[{}]", quoted(&node.label))
            } else {
                name
            };
            if node.rows.is_empty() {
                return format!("{}{name}", node.id);
            }
            let rows: Vec<String> = node
                .rows
                .iter()
                .map(|row| {
                    let (column, rest) = row.split_once(": ").unwrap_or((row, ""));
                    let (kind, keys) = rest.split_once("  ").unwrap_or((rest, ""));
                    let keys = keys.split_whitespace().collect::<Vec<_>>().join(", ");
                    format!("    {kind} {column} {keys}").trim_end().to_owned()
                })
                .collect();
            format!("{}{name} {{\n{}\n  }}", node.id, rows.join("\n"))
        });
    }
    for (key, edge) in edges(graph) {
        out.line(1, &key, |words| {
            let label = words.unwrap_or_else(|| edge.label.clone());
            format!(
                "{} {}{}{} {} : {}",
                edge.from,
                end_mark(edge.tail, true),
                if edge.dashed { ".." } else { "--" },
                end_mark(edge.head, false),
                edge.to,
                quoted(&label)
            )
        });
    }
}

fn sequence(out: &mut Out<'_>, sequence: &Sequence) {
    for person in &sequence.people {
        out.line(1, &format!("person:{}", person.id), |words| {
            let kind = if person.actor { "actor" } else { "participant" };
            let label = words.unwrap_or_else(|| person.label.clone());
            if label == person.id {
                format!("{kind} {label}")
            } else {
                format!("{kind} {} as {label}", person.id)
            }
        });
    }
    let mut seen: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    let mut key = |base: String| {
        let n = seen.entry(base.clone()).or_insert(0);
        *n = n.saturating_add(1);
        format!("{base}#{n}")
    };
    let mut deep = 1_usize;
    for event in &sequence.events {
        match event {
            Event::Message(m) => {
                let k = key(format!("message:{}>{}:{}", m.from, m.to, m.text));
                out.line(deep, &k, |words| {
                    let arrow = match (m.dashed, m.head) {
                        (false, Head::Arrow) => "->>",
                        (true, Head::Arrow) => "-->>",
                        (false, Head::Bar) => "-x",
                        (true, Head::Bar) => "--x",
                        (false, _) => "->",
                        (true, _) => "-->",
                    };
                    let mark = if m.activate {
                        "+"
                    } else if m.deactivate {
                        "-"
                    } else {
                        ""
                    };
                    let text = words.unwrap_or_else(|| m.text.clone());
                    format!("{}{arrow}{mark}{}: {text}", m.from, m.to)
                });
            }
            Event::Note { side, over, text } => {
                let k = key(format!("note:{}", super::geometry::wrap(text, 18)));
                out.line(deep, &k, |words| {
                    let place = match side {
                        NoteSide::Over => "over",
                        NoteSide::Left => "left of",
                        NoteSide::Right => "right of",
                    };
                    let text = words.unwrap_or_else(|| text.clone());
                    format!("Note {place} {}: {text}", over.join(","))
                });
            }
            Event::Open { kind, text } => {
                out.plain(deep, format!("{} {text}", kind.word()).trim_end());
                deep = deep.saturating_add(1);
            }
            Event::Else { text } => {
                out.plain(deep.saturating_sub(1), format!("else {text}").trim_end());
            }
            Event::Close => {
                deep = deep.saturating_sub(1).max(1);
                out.plain(deep, "end");
            }
            Event::Activate(id) => out.plain(deep, &format!("activate {id}")),
            Event::Deactivate(id) => out.plain(deep, &format!("deactivate {id}")),
        }
    }
}

fn lists(out: &mut Out<'_>, lists: &[List]) {
    for list in lists {
        out.line(1, &format!("list:{}", list.heading), |words| {
            format!("list {}", words.unwrap_or_else(|| list.heading.clone()))
        });
        for line in &list.lines {
            match line.strip_prefix('~') {
                Some(struck) => out.plain(2, &format!("- ~~{struck}~~")),
                None => out.plain(2, &format!("- {line}")),
            }
        }
    }
}

fn timeline(out: &mut Out<'_>, t: &Timeline) {
    let mut section = None;
    for period in &t.periods {
        if period.section != section {
            section = period.section;
            if let Some(name) = section.and_then(|s| t.sections.get(s)) {
                out.plain(1, &format!("section {name}"));
            }
        }
        out.line(1, &format!("period:{}", period.label), |words| {
            let mut line = words.unwrap_or_else(|| period.label.clone());
            for event in &period.events {
                line.push_str(" : ");
                line.push_str(event);
            }
            line
        });
    }
}

/// The diagram as text that reads back as the same diagram.
pub(crate) fn write(doc: &Doc, now: &dyn Fn(&str) -> Now) -> String {
    let mut out = Out {
        text: String::new(),
        now,
    };
    let head = match &doc.body {
        Body::Flow(g) => format!("flowchart {}", way(g.direction)),
        Body::State(_) => "stateDiagram-v2".to_owned(),
        Body::Tables(_) => "erDiagram".to_owned(),
        Body::Sequence(_) => "sequenceDiagram".to_owned(),
        Body::Timeline(_) => "timeline".to_owned(),
        Body::Grid(_) => "grid".to_owned(),
        Body::Lists(_) => "lists".to_owned(),
        Body::Quadrants(_) => "quadrantChart".to_owned(),
        Body::Screen(s) => match s.device {
            Device::Phone => "screen phone".to_owned(),
            Device::Browser => "screen browser".to_owned(),
        },
    };
    out.plain(0, &head);
    if let Some(title) = &doc.title {
        out.plain(1, &format!("title {title}"));
    }
    match &doc.body {
        Body::Flow(graph) => flow(&mut out, graph),
        Body::State(graph) => {
            if graph.direction != Direction::Down {
                out.plain(1, &format!("direction {}", way(graph.direction)));
            }
            states(&mut out, graph, None, 1);
        }
        Body::Tables(graph) => tables(&mut out, graph),
        Body::Sequence(s) => sequence(&mut out, s),
        Body::Timeline(t) => timeline(&mut out, t),
        Body::Grid(g) => {
            if !g.columns.is_empty() {
                out.plain(1, &format!("columns: {}", g.columns.join(" | ")));
            }
            for (r, row) in g.rows.iter().enumerate() {
                let cells: Vec<String> = row
                    .cells
                    .iter()
                    .enumerate()
                    .map(|(c, cell)| {
                        let now = (out.now)(&format!("cell:{r}:{c}"));
                        if now.removed {
                            String::new()
                        } else {
                            now.words.unwrap_or_else(|| cell.clone())
                        }
                    })
                    .collect();
                out.plain(1, &format!("{}: {}", row.head, cells.join(" | ")));
            }
        }
        Body::Quadrants(q) => {
            out.plain(1, &format!("x-axis {} --> {}", q.x[0], q.x[1]));
            out.plain(1, &format!("y-axis {} --> {}", q.y[0], q.y[1]));
            for (n, name) in (1_u32..).zip(&q.names) {
                out.plain(1, &format!("quadrant-{n} {name}"));
            }
            for dot in &q.dots {
                out.line(1, &format!("dot:{}", dot.label), |words| {
                    let label = words.unwrap_or_else(|| dot.label.clone());
                    let part = |v: u16| f64::from(v) / 1_000.0;
                    format!("{label}: [{}, {}]", part(dot.x), part(dot.y))
                });
            }
        }
        Body::Lists(all) => lists(&mut out, all),
        Body::Screen(s) => {
            for element in &s.elements {
                out.plain(
                    1,
                    format!("{} {}", element.widget.word(), element.words.join(" | ")).trim_end(),
                );
            }
        }
    }
    out.text
}
