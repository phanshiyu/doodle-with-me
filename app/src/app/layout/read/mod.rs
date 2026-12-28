//! Reads the plan language: a part of Mermaid, with `grid` and `screen` added in the same spirit.
//! It never fails. A line it can't read is skipped and said, and the rest still works.

use crate::domain::page::Colour;

use super::doc::{Body, Doc, Graph};

mod flow;
mod other;
mod sequence;
mod tables;

/// The longest plan that is read, in characters.
pub(crate) const MOST_TEXT: usize = 20_000;
/// The most lines that are read.
const MOST_LINES: usize = 600;
/// The most parts of a kind one diagram holds.
pub(super) const MOST_PARTS: usize = 120;
/// The most connections or messages.
pub(super) const MOST_LINKS: usize = 240;
/// The longest label.
pub(crate) const MOST_LABEL: usize = 200;
/// The most skipped lines that are told.
const MOST_SKIPPED: usize = 12;

/// The lines that were left out, each with its number and why.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Skipped {
    lines: Vec<String>,
    more: usize,
}

impl Skipped {
    pub(super) fn say(&mut self, number: usize, why: &str) {
        if self.lines.len() < MOST_SKIPPED {
            self.lines.push(format!("line {number} skipped: {why}"));
        } else {
            self.more = self.more.saturating_add(1);
        }
    }

    /// Words past the most one label holds: told with the line and the words.
    pub(super) fn cut(&mut self, number: usize, words: &str) {
        if self.lines.len() < MOST_SKIPPED {
            self.lines.push(format!(
                "line {number}: words cut off after {MOST_LABEL} letters, these don't fit: \"{words}\""
            ));
        }
    }

    pub(crate) fn told(&self) -> Vec<String> {
        let mut told = self.lines.clone();
        if self.more > 0 {
            told.push(format!("and {} more lines skipped", self.more));
        }
        told
    }
}

/// One line with its number, counted from 1, without its comment and outer space.
#[derive(Debug, Clone, Copy)]
pub(super) struct Line<'a> {
    pub(super) number: usize,
    pub(super) text: &'a str,
}

/// The words of a label: without quotes, `<br/>` as a space, held to `MOST_LABEL`.
pub(super) fn label(raw: &str) -> String {
    let raw = raw.trim();
    let raw = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(raw);
    let spaced = raw
        .replace("<br/>", " ")
        .replace("<br>", " ")
        .replace("\\n", " ");
    let flat = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars()
        .filter(|c| !c.is_control())
        .take(MOST_LABEL)
        .collect::<String>()
        .replace('"', "'")
}

/// A node's words: `<br/>` starts a second line, for the detail of a thing inside it.
pub(super) fn detailed(raw: &str) -> String {
    let split = raw
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace("\\n", "\n");
    let raw = split.trim();
    let raw = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(raw);
    raw.lines()
        .map(label)
        .filter(|line| !line.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn colour(word: &str) -> Option<Colour> {
    match word.trim() {
        "blue" => Some(Colour::Blue),
        "green" => Some(Colour::Green),
        "yellow" => Some(Colour::Yellow),
        "red" => Some(Colour::Red),
        "plain" => Some(Colour::Plain),
        _ => None,
    }
}

/// Splits off the first word.
pub(super) fn word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    text.split_once(char::is_whitespace)
        .map_or((text, ""), |(first, rest)| (first, rest.trim()))
}

/// The plan as a diagram, and what of it was left out.
pub(crate) fn read(text: &str) -> (Doc, Skipped) {
    let mut skipped = Skipped::default();
    let held: String = text.chars().take(MOST_TEXT).collect();
    if held.len() < text.len() {
        skipped.say(0, "the plan is too long; the end is left out");
    }
    let mut title = None;
    let mut lines: Vec<Line<'_>> = Vec::new();
    let mut front = false;
    for (number, raw) in (1_usize..).zip(held.lines()) {
        if number > MOST_LINES {
            skipped.say(number, "too many lines; the rest is left out");
            break;
        }
        let text = raw.split("%%").next().unwrap_or_default().trim();
        // Mermaid's front matter carries a title.
        if text == "---" && (front || lines.is_empty()) {
            front = !front;
            continue;
        }
        if front {
            if let Some(rest) = text.strip_prefix("title:") {
                title = Some(label(rest));
            }
            continue;
        }
        if !text.is_empty() && !text.starts_with("```") {
            // Any run of words between the marks of the language is one label.
            let marks = ['[', ']', '(', ')', '{', '}', '|', ':', '"'];
            for part in text.replace("<br/>", "|").replace("<br>", "|").split(marks) {
                let over: String = part.trim().chars().skip(MOST_LABEL).collect();
                if !over.is_empty() {
                    skipped.cut(number, &over);
                }
            }
            lines.push(Line {
                number,
                text: text.trim_end_matches(';'),
            });
        }
    }
    let Some((top, rest)) = lines.split_first() else {
        skipped.say(1, "the plan is empty");
        return (Doc::default(), skipped);
    };
    let (kind, after) = word(top.text);
    let mut doc = Doc {
        title,
        body: Body::default(),
    };
    doc.body = match kind {
        "flowchart" | "graph" => Body::Flow(flow::read(after, rest, &mut doc.title, &mut skipped)),
        "stateDiagram-v2" | "stateDiagram" => {
            Body::State(tables::states(rest, &mut doc.title, &mut skipped))
        }
        "erDiagram" => Body::Tables(tables::entities(rest, &mut doc.title, &mut skipped)),
        "sequenceDiagram" => Body::Sequence(sequence::read(rest, &mut doc.title, &mut skipped)),
        "timeline" => Body::Timeline(other::timeline(rest, &mut doc.title, &mut skipped)),
        "lists" => Body::Lists(other::lists(rest, &mut doc.title, &mut skipped)),
        "grid" => Body::Grid(other::grid(rest, &mut doc.title, &mut skipped)),
        "quadrantChart" => Body::Quadrants(other::quadrants(rest, &mut doc.title, &mut skipped)),
        "screen" => Body::Screen(other::screen(after, rest, &mut doc.title, &mut skipped)),
        _ => {
            skipped.say(
                top.number,
                "a plan starts with flowchart, sequenceDiagram, erDiagram, stateDiagram-v2, \
                 timeline, grid, quadrantChart or screen; this one is read as a flowchart",
            );
            Body::Flow(flow::read("", &lines, &mut doc.title, &mut skipped))
        }
    };
    if empty(&doc.body) {
        skipped.say(top.number, "there is nothing to draw in this plan");
    }
    (doc, skipped)
}

const fn graph_empty(graph: &Graph) -> bool {
    graph.nodes.is_empty() && graph.areas.is_empty()
}

fn empty(body: &Body) -> bool {
    match body {
        Body::Flow(g) | Body::State(g) | Body::Tables(g) => graph_empty(g),
        Body::Sequence(s) => s.people.is_empty(),
        Body::Timeline(t) => t.periods.is_empty(),
        Body::Grid(g) => g.columns.is_empty() && g.rows.is_empty(),
        Body::Quadrants(q) => q.dots.is_empty() && q.names.iter().all(String::is_empty),
        Body::Screen(s) => s.elements.is_empty(),
        Body::Lists(l) => l.is_empty(),
    }
}
