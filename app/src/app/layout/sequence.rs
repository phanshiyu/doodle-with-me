//! Sequence diagrams: a column for each who takes part, a row for each thing that passes, in order.

use std::collections::BTreeMap;

use crate::domain::page::{Colour, Form, Kind};
use crate::scene::{Point, Rect};

use super::doc::{Event, Message, NoteSide, Participant, Sequence};
use super::geometry::{FONT, count, room, step, wrap};
use super::nodes::Was;
use super::piece::{self, Names, Piece};

/// Between two columns at least, and between rows.
const COLUMN: f64 = 40.0;
const ROW: f64 = 18.0;
/// How wide the bar of a busy participant is.
const BAR: f64 = 12.0;
/// A message a participant sends to itself goes this far out.
const LOOP: f64 = 46.0;

fn person_key(id: &str) -> String {
    format!("person:{id}")
}

struct Columns {
    ids: Vec<String>,
    centres: Vec<f64>,
    widths: Vec<f64>,
    head: f64,
}

impl Columns {
    fn at(&self, id: &str) -> f64 {
        self.ids
            .iter()
            .position(|i| i == id)
            .and_then(|n| self.centres.get(n))
            .copied()
            .unwrap_or(0.0)
    }

    fn number(&self, id: &str) -> usize {
        self.ids.iter().position(|i| i == id).unwrap_or(0)
    }

    /// The columns are as far apart as their heads and the words between them need.
    fn new(people: &[Participant], events: &[Event], origin: Point, was: &Was) -> Self {
        let ids: Vec<String> = people.iter().map(|p| p.id.clone()).collect();
        let widths: Vec<f64> = people
            .iter()
            .map(|p| step((room(&wrap(&p.label, 14), FONT).0 + 32.0).max(120.0)))
            .collect();
        let mut gaps: Vec<f64> = widths
            .windows(2)
            .map(|w| match w {
                [a, b] => a / 2.0 + b / 2.0 + COLUMN,
                _ => COLUMN,
            })
            .collect();
        let number = |id: &str| ids.iter().position(|i| i == id).unwrap_or(0);
        // What has to fit between two columns, the shortest spans first.
        let mut spans: Vec<(usize, usize, f64)> = events
            .iter()
            .filter_map(|event| match event {
                Event::Message(m) => {
                    let (a, b) = (number(&m.from), number(&m.to));
                    let words = room(&wrap(&m.text, 24), FONT).0 + 40.0;
                    if a == b {
                        Some((a, a.saturating_add(1), words + LOOP))
                    } else {
                        Some((a.min(b), a.max(b), words))
                    }
                }
                Event::Note { side, over, text } => {
                    let a = over.first().map_or(0, |o| number(o));
                    let words = room(&wrap(text, 18), FONT).0 + 40.0;
                    match side {
                        NoteSide::Right => Some((a, a.saturating_add(1), words + COLUMN)),
                        NoteSide::Left => a.checked_sub(1).map(|l| (l, a, words + COLUMN)),
                        NoteSide::Over => None,
                    }
                }
                _ => None,
            })
            .collect();
        spans.sort_by_key(|s| s.1.saturating_sub(s.0));
        for (a, b, need) in spans {
            let have: f64 = gaps.iter().take(b).skip(a).sum();
            let held = gaps.len().min(b).saturating_sub(a);
            if held > 0 && have < need {
                for gap in gaps.iter_mut().take(b).skip(a) {
                    *gap += (need - have) / count(held);
                }
            }
        }
        let mut centres = Vec::with_capacity(ids.len());
        let mut at = origin.0 + widths.first().map_or(0.0, |w| w / 2.0);
        for (n, id) in ids.iter().enumerate() {
            // Where the person has put one, or where it already is, is where it stays.
            if let Some(rect) = was.rects.get(&person_key(id)) {
                at = rect.centre().0;
            }
            centres.push(at.round());
            at += gaps.get(n).copied().unwrap_or(0.0);
        }
        let head = people
            .iter()
            .map(|p| {
                let h = room(&wrap(&p.label, 14), FONT).1;
                if p.actor {
                    h + 76.0
                } else {
                    (h + 30.0).max(56.0)
                }
            })
            .fold(56.0, f64::max);
        Self {
            ids,
            centres,
            widths,
            head,
        }
    }
}

/// A frame round some messages while it is being laid out.
struct Block {
    key: String,
    name: String,
    label: String,
    top: f64,
    low: usize,
    high: usize,
    depth: usize,
    /// Where the next thing inside goes, when nothing is yet.
    elses: Vec<(f64, String)>,
}

struct Bar {
    person: String,
    top: f64,
    /// The piece that opened it, by position.
    owner: usize,
    bottom: Option<f64>,
}

struct Laying<'a> {
    columns: Columns,
    y: f64,
    names: Names,
    pieces: Vec<Piece>,
    /// The blocks open now.
    open: Vec<Block>,
    bars: Vec<Bar>,
    seen: BTreeMap<String, u32>,
    steps: u32,
    notes: u32,
    people: &'a [Participant],
}

impl Laying<'_> {
    fn key(&mut self, base: &str) -> String {
        let n = self.seen.entry(base.to_owned()).or_insert(0);
        *n = n.saturating_add(1);
        format!("{base}#{n}")
    }

    fn spans(&mut self, a: usize, b: usize) {
        for block in &mut self.open {
            block.low = block.low.min(a);
            block.high = block.high.max(b);
        }
    }

    fn busy(&self, id: &str) -> bool {
        self.bars
            .iter()
            .any(|b| b.person == id && b.bottom.is_none())
    }

    fn close_bar(&mut self, id: &str, at: f64) {
        if let Some(bar) = self
            .bars
            .iter_mut()
            .rev()
            .find(|b| b.person == id && b.bottom.is_none())
        {
            bar.bottom = Some(at);
        }
    }

    fn holder(&self) -> Option<String> {
        self.open.last().map(|b| b.key.clone())
    }

    fn message(&mut self, m: &Message) {
        self.steps = self.steps.saturating_add(1);
        let text = wrap(&m.text, 24);
        let (_, text_height) = room(&text, FONT);
        let text_height = if text.is_empty() { 0.0 } else { text_height };
        let itself = m.from == m.to;
        let y = (self.y + text_height / 2.0 + 14.0).round();
        let started = m.activate;
        let (from, to) = (self.columns.at(&m.from), self.columns.at(&m.to));
        let (first, last) = (self.columns.number(&m.from), self.columns.number(&m.to));
        self.spans(first.min(last), first.max(last));
        let edge = |x: f64, busy: bool, toward: f64| {
            let off = if busy { BAR / 2.0 + 3.0 } else { 3.0 };
            if toward >= x { x + off } else { x - off }
        };
        let way: Vec<Point> = if itself {
            let x = edge(from, self.busy(&m.from), f64::MAX);
            vec![(x, y), (x + LOOP, y), (x + LOOP, y + 30.0), (x, y + 30.0)]
        } else {
            vec![
                (edge(from, self.busy(&m.from), to), y),
                (edge(to, self.busy(&m.to) || started, from), y),
            ]
        };
        let mut mark = piece::path(Kind::Arrow, &way, Colour::Plain);
        mark.label.clone_from(&text);
        mark.dashed = m.dashed;
        mark.head = Some(m.head);
        if itself && !text.is_empty() {
            // Beside the loop, not across it.
            mark.label.clear();
            let label = piece::words(
                way.first().map_or(from, |p| p.0) + LOOP + 10.0,
                y + 15.0 - room(&text, FONT).1 / 2.0,
                &text,
                FONT,
            );
            mark.with.push(label);
        }
        if m.deactivate {
            self.close_bar(&m.from, y);
        }
        let number = self.pieces.len();
        if started {
            self.bars.push(Bar {
                person: m.to.clone(),
                top: y,
                owner: number,
                bottom: None,
            });
        }
        let key = self.key(&format!("message:{}>{}:{}", m.from, m.to, m.text));
        let name = self.names.take(&format!("step {}", self.steps));
        let mut piece = Piece::new(key, name, mark);
        let label = |id: &str| {
            self.people
                .iter()
                .find(|p| p.id == id)
                .map_or_else(|| id.to_owned(), |p| p.label.clone())
        };
        piece.aliases = vec![
            format!("{} -> {}", label(&m.from), label(&m.to)),
            format!("{}->{}", m.from, m.to),
        ];
        if !m.text.is_empty() {
            piece.aliases.push(m.text.clone());
        }
        piece.ends = Some([person_key(&m.from), person_key(&m.to)]);
        piece.needs = vec![person_key(&m.from)];
        if !itself {
            piece.needs.push(person_key(&m.to));
        }
        piece.holder = self.holder();
        self.pieces.push(piece);
        self.y = y + if itself { 30.0 } else { 0.0 } + ROW;
    }

    fn note(&mut self, side: NoteSide, over: &[String], text: &str) {
        self.notes = self.notes.saturating_add(1);
        let text = wrap(text, 18);
        let (w, h) = room(&text, FONT);
        let height = h + 20.0;
        let xs: Vec<f64> = over.iter().map(|o| self.columns.at(o)).collect();
        let first = xs.first().copied().unwrap_or(0.0);
        let last = xs.last().copied().unwrap_or(first);
        let (low, high) = (first.min(last), first.max(last));
        let width = match side {
            NoteSide::Over => (high - low + 60.0).max(w + 24.0),
            _ => w + 24.0,
        };
        let x = match side {
            NoteSide::Over => (low + high - width) / 2.0,
            NoteSide::Right => first + 14.0,
            NoteSide::Left => first - 14.0 - width,
        };
        for o in over {
            let n = self.columns.number(o);
            self.spans(n, n);
        }
        let mut mark = piece::boxed(
            Kind::Box,
            Rect::new(x, self.y + 8.0, width, height),
            &text,
            Colour::Yellow,
        );
        mark.form = Some(Form::Cell);
        let key = self.key(&format!("note:{text}"));
        let name = self.names.take(&format!("note {}", self.notes));
        let mut piece = Piece::new(key, name, mark);
        piece.aliases = vec![text.replace('\n', " ")];
        piece.needs = over.iter().map(|o| person_key(o)).collect();
        piece.holder = self.holder();
        self.pieces.push(piece);
        self.y += height + ROW + 8.0;
    }

    fn close(&mut self) {
        let Some(block) = self.open.pop() else { return };
        let inset = count(block.depth) * 10.0;
        let half = |n: usize| self.columns.widths.get(n).map_or(60.0, |w| w / 2.0);
        let left =
            self.columns.centres.get(block.low).copied().unwrap_or(0.0) - half(block.low) - 14.0
                + inset;
        let right =
            self.columns.centres.get(block.high).copied().unwrap_or(0.0) + half(block.high) + 14.0
                - inset;
        let width = (right - left).max(room(&block.label, 16).0 + 40.0);
        let bottom = self.y + 4.0;
        let mut mark = piece::boxed(
            Kind::Box,
            Rect::new(left, block.top, width, bottom - block.top),
            "",
            Colour::Plain,
        );
        mark.form = Some(Form::Cell);
        mark.dashed = true;
        // A frame round things: words and arrows may lie on it.
        mark.titled = true;
        let mut title = piece::words(left + 8.0, block.top + 6.0, &block.label, 16);
        title.colour = Colour::Blue;
        mark.with.push(title);
        let mut piece = Piece::new(block.key.clone(), block.name, mark);
        piece.framing = true;
        piece.holder = self.holder();
        piece.aliases = vec![block.label.clone()];
        for (y, text) in block.elses {
            let line = [(left, y), (left + width, y)];
            let mut line = piece::path(Kind::Line, &line, Colour::Plain);
            line.dashed = true;
            piece.mark.with.push(line);
            if !text.is_empty() {
                piece
                    .mark
                    .with
                    .push(piece::words(left + 8.0, y + 4.0, &format!("[{text}]"), 16));
            }
        }
        self.pieces.push(piece);
        self.y = bottom + ROW;
    }

    fn event(&mut self, event: &Event) {
        match event {
            Event::Message(m) => self.message(m),
            Event::Note { side, over, text } => self.note(*side, over, text),
            Event::Open { kind, text } => {
                let label = if text.is_empty() {
                    kind.word().to_owned()
                } else {
                    format!("{} [{text}]", kind.word())
                };
                let key = self.key(&format!("block:{label}"));
                let name = self.names.take(&label);
                self.open.push(Block {
                    key,
                    name,
                    label,
                    top: self.y,
                    low: usize::MAX,
                    high: 0,
                    depth: self.open.len(),
                    elses: Vec::new(),
                });
                self.y += 36.0;
            }
            Event::Else { text } => {
                let y = self.y + 2.0;
                if let Some(block) = self.open.last_mut() {
                    block.elses.push((y, text.clone()));
                    self.y += 34.0;
                }
            }
            Event::Close => self.close(),
            Event::Activate(id) => {
                let owner = self.pieces.len().saturating_sub(1);
                self.bars.push(Bar {
                    person: id.clone(),
                    top: self.y - ROW,
                    owner,
                    bottom: None,
                });
            }
            Event::Deactivate(id) => self.close_bar(id, self.y - ROW),
        }
    }
}

pub(super) fn pieces(sequence: &Sequence, origin: Point, was: &Was) -> Vec<Piece> {
    let columns = Columns::new(&sequence.people, &sequence.events, origin, was);
    let head = columns.head;
    let mut laying = Laying {
        columns,
        y: origin.1 + head + 16.0,
        names: Names::default(),
        pieces: Vec::new(),
        open: Vec::new(),
        bars: Vec::new(),
        seen: BTreeMap::new(),
        steps: 0,
        notes: 0,
        people: &sequence.people,
    };
    let person_names: Vec<String> = sequence
        .people
        .iter()
        .map(|p| laying.names.take(&p.label))
        .collect();
    for event in &sequence.events {
        laying.event(event);
    }
    while !laying.open.is_empty() {
        laying.close();
    }
    let end = laying.y + 10.0;
    for bar in &laying.bars {
        let x = laying.columns.at(&bar.person);
        let bottom = bar.bottom.unwrap_or(end - 10.0).max(bar.top + 14.0);
        let mut mark = piece::boxed(
            Kind::Box,
            Rect::new(x - BAR / 2.0, bar.top, BAR, bottom - bar.top),
            "",
            Colour::Blue,
        );
        mark.form = Some(Form::Cell);
        if let Some(owner) = laying.pieces.get_mut(bar.owner) {
            owner.mark.with.push(mark);
        }
    }
    let mut pieces: Vec<Piece> = sequence
        .people
        .iter()
        .zip(person_names)
        .zip(laying.columns.centres.iter().zip(&laying.columns.widths))
        .map(|((person, name), (&centre, &width))| {
            let colour = if person.actor {
                Colour::Plain
            } else {
                Colour::Blue
            };
            let mut mark = piece::boxed(
                Kind::Box,
                Rect::new(centre - width / 2.0, origin.1, width, head),
                &wrap(&person.label, 14),
                colour,
            );
            mark.form = person.actor.then_some(Form::Person);
            let line = [(centre, origin.1 + head + 4.0), (centre, end)];
            let mut line = piece::path(Kind::Line, &line, Colour::Plain);
            line.dashed = true;
            mark.with.push(line);
            let mut piece = Piece::new(person_key(&person.id), name, mark);
            piece.aliases = vec![person.id.clone()];
            piece
        })
        .collect();
    // A block comes along with the first thing in it, so it goes before them in the list.
    pieces.append(&mut laying.pieces);
    pieces
}
