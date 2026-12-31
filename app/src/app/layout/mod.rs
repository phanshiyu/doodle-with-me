//! Where the parts of a diagram go. Pure: the plan as text, what is already on the board and where
//! it stays in; places out.
//!
//! A `Book` holds the diagrams of a call. A plan draws nothing: it says where every part would go,
//! and the pen shows them one at a time.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::arrange::{Answer, Question};
use crate::domain::page::Mark;
use crate::domain::talk::{Place, Planning, Side, Stock};
use crate::scene::{
    CELL, Cells, Item, Plans, Rect, SPARE, Scene, cells_of, check, crossings, path_of, pixel,
    sentence,
};

pub(crate) use geometry::{list_size, unwrap_row, wrap_row};
pub(crate) use nodes::Was;
pub(crate) use piece::Piece;
pub(crate) use write::Now;

mod areas;
mod charts;
mod clear;
mod doc;
mod elk;
mod fold;
mod gate;
mod geometry;
mod graph;
mod keep;
mod nodes;
mod piece;
mod promises;
pub(crate) use promises::SHAPE_GAP;

/// The room an arrow needs to carry words that long: with them, the line before them and the
/// line and head after them.
pub(crate) fn room_for_words(words: f64) -> f64 {
    promises::LINE_BEFORE + words + promises::LINE_HEAD
}
mod read;
pub(crate) mod route;
mod score;
#[cfg(test)]
pub(crate) use nodes::words_at;
mod sequence;
mod snap;
mod tidy;
mod tracks;
mod write;

use doc::{Body, Doc, Event};

/// How near a shape or a point of an arrow has to be to where the plan has it to count as
/// there.
pub(crate) const STANDS: f64 = 24.0;
/// The most diagrams one call holds.
const MOST_DIAGRAMS: usize = 12;
/// Where the first diagram of a board goes.
const FIRST: (f64, f64) = (120.0, 200.0);
/// The size of a diagram's title.
const TITLE_FONT: u16 = 28;
/// The key of the piece that is a diagram's title.
pub(crate) const TITLE_KEY: &str = "title";

/// One diagram: what was asked for, where everything would go, and what has been shown.
#[derive(Debug, Default, Clone)]
pub(crate) struct Diagram {
    pub(crate) name: String,
    doc: Doc,
    pub(crate) pieces: Vec<Piece>,
    /// The shape each shown piece was given, by key.
    shown: BTreeMap<String, String>,
    /// The parts that were put in cells: where they are whatever the layout would say.
    pins: BTreeMap<String, Rect>,
    /// Laid out afresh by a change, so parts move together.
    relaid: bool,
    /// Loose shapes that were drawn onto it, beside a part or joined to one.
    joined: BTreeSet<String>,
    /// Reasons the agent gave for parts that lie on each other.
    excused: Vec<clear::Kept>,
    /// The parts the agent has spoken about, by key: one that was cut off may be shown again
    /// without a word.
    spoken: BTreeSet<String>,
}

/// What has become of a piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Hidden,
    Shown,
    /// Shown, but the plan has since changed it or moved it.
    Stale,
    /// The person has changed it.
    Theirs,
    /// The person took it away.
    Removed,
}

impl Diagram {
    pub(crate) fn piece(&self, key: &str) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.key == key)
    }

    /// Whether the agent has spoken about this part, so that showing it again needs no sentence.
    pub(crate) fn has_spoken_of(&self, key: &str) -> bool {
        self.spoken.contains(key)
    }

    /// The agent is speaking about this part as it shows it.
    pub(crate) fn speaks_of(&mut self, key: &str) {
        self.spoken.insert(key.to_owned());
    }

    /// Loose shapes that have become part of it.
    pub(crate) const fn joined(&self) -> &BTreeSet<String> {
        &self.joined
    }

    pub(crate) fn join(&mut self, shape: &str) {
        self.joined.insert(shape.to_owned());
    }

    /// Whether the agent wrote a reason, with the plan, for the two parts these shapes show.
    pub(crate) fn excuses(&self, a: &str, b: &str) -> bool {
        let key = |shape: &str| {
            self.shown
                .iter()
                .find(|(_, s)| s.as_str() == shape)
                .map(|(key, _)| key.as_str())
        };
        key(a)
            .zip(key(b))
            .is_some_and(|(x, y)| self.excused.iter().any(|k| k.holds_for(&self.pieces, x, y)))
    }

    /// Whether this shape shows a part of it, or has joined it.
    pub(crate) fn holds(&self, shape: &str) -> bool {
        self.joined.contains(shape) || self.shown.values().any(|s| s == shape)
    }

    /// The shapes its pieces were given on the board.
    pub(crate) fn shapes(&self) -> Vec<String> {
        self.shown.values().cloned().collect()
    }

    pub(crate) fn shape(&self, key: &str) -> Option<&str> {
        self.shown.get(key).map(String::as_str)
    }

    /// Whether it reads in order, so that when one part shifts the rest do too.
    pub(crate) const fn in_order(&self) -> bool {
        self.relaid
            || !matches!(
                self.doc.body,
                Body::Flow(_) | Body::State(_) | Body::Tables(_)
            )
    }

    pub(crate) fn show(&mut self, key: &str, shape: &str) {
        self.shown.insert(key.to_owned(), shape.to_owned());
    }

    pub(crate) fn status(&self, key: &str, scene: &Scene) -> Status {
        let Some(shape) = self.shown.get(key) else {
            return Status::Hidden;
        };
        if scene.erasing(shape) {
            return Status::Hidden;
        }
        if let Some(item) = scene.item(shape) {
            // Where the person put it is theirs, and the plan leaves it there.
            if scene.is_placed(shape) {
                return Status::Shown;
            }
            // An area with nothing shown in it stays as it was drawn.
            let stale = !self.waits(key, scene, &[])
                && self
                    .target(key, scene, &[])
                    .is_some_and(|p| differs(&p, &item.mark) || self.goes_another_way(&p, scene));
            return if stale { Status::Stale } else { Status::Shown };
        }
        if scene.theirs(shape).is_some() {
            Status::Theirs
        } else if scene.taken_away(shape) {
            Status::Removed
        } else {
            Status::Hidden
        }
    }

    /// Whether an arrow on the board goes another way than its plan, though the two things it
    /// joins stand where the plan has them. It is tied to them, so only a changed plan does this.
    fn goes_another_way(&self, piece: &Piece, scene: &Scene) -> bool {
        let drawn = self
            .shown
            .get(&piece.key)
            .and_then(|shape| scene.item(shape));
        let (Some(drawn), Some(ends), true) = (drawn, piece.ends.as_ref(), piece.tied) else {
            return false;
        };
        let stand = ends.iter().all(|key| {
            let planned = self.piece(key).map(Piece::rect);
            let at = self.shown.get(key).and_then(|shape| scene.item(shape));
            planned.zip(at).is_some_and(|(planned, at)| {
                let ((x, y), (px, py)) = (Rect::of(&at.mark).centre(), planned.centre());
                (x - px).abs() < STANDS && (y - py).abs() < STANDS
            })
        });
        // Where the page draws a tied end differs by a few pixels from where it was asked to.
        let turns = |mark| promises::turns_of(&path_of(mark));
        let (now, planned) = (turns(&drawn.mark), turns(&piece.mark));
        stand
            && (now.len() != planned.len()
                || now
                    .iter()
                    .zip(&planned)
                    .any(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) >= STANDS))
    }

    /// What the pen takes to its new place without a word after the plan changed, the first of
    /// it: anything out of date in a diagram laid out afresh, else an arrow that now goes
    /// another way. Moving it takes the rest along.
    pub(crate) fn to_glide(&self, scene: &Scene, relaid: bool) -> Option<String> {
        if relaid {
            return self.stale(scene).into_iter().next();
        }
        self.pieces
            .iter()
            .find(|p| self.goes_another_way(p, scene))
            .map(|p| p.name.clone())
    }

    /// A piece as it should be drawn now. An area is as large as what is shown in it, and what
    /// is about to be.
    pub(crate) fn target(&self, key: &str, scene: &Scene, coming: &[&str]) -> Option<Piece> {
        let mut piece = self.piece(key)?.clone();
        if is_area(key)
            && let Some(held) = self.held(key, scene, coming, 0)
        {
            let title = geometry::room(&piece.mark.label, geometry::FONT).0;
            let rect = keep::around(held, title);
            piece.mark.x = pixel(rect.x);
            piece.mark.y = pixel(rect.y);
            piece.mark.width = pixel(rect.width);
            piece.mark.height = pixel(rect.height);
        }
        Some(piece)
    }

    /// Whether this is an area with parts, none of them shown or about to be: there is nothing
    /// to draw it round yet.
    pub(crate) fn waits(&self, key: &str, scene: &Scene, coming: &[&str]) -> bool {
        is_area(key)
            && self.pieces.iter().any(|p| p.holder.as_deref() == Some(key))
            && self.held(key, scene, coming, 0).is_none()
    }

    /// The room taken by what an area holds, of what is on the board or about to be.
    fn held(&self, key: &str, scene: &Scene, coming: &[&str], deep: usize) -> Option<Rect> {
        if deep > 8 {
            return None;
        }
        self.pieces
            .iter()
            .filter(|p| p.holder.as_deref() == Some(key))
            .filter_map(|p| {
                if is_area(&p.key) {
                    let inner = self.held(&p.key, scene, coming, deep.saturating_add(1))?;
                    let title = geometry::room(&p.mark.label, geometry::FONT).0;
                    return Some(keep::around(inner, title));
                }
                if coming.contains(&p.key.as_str()) {
                    return Some(if p.mark.count.is_some() {
                        keep::with_count(p.rect())
                    } else {
                        p.rect()
                    });
                }
                let shape = self.shown.get(&p.key).filter(|s| !scene.erasing(s))?;
                scene.item(shape).map(|i| {
                    let rect = Rect::of(&i.mark);
                    if i.mark.count.is_some() {
                        keep::with_count(rect)
                    } else {
                        rect
                    }
                })
            })
            .reduce(Rect::union)
    }

    /// Where a piece is on the board: where it was drawn or the person put it, else where it
    /// would go.
    pub(crate) fn place(&self, key: &str, scene: &Scene) -> Option<Rect> {
        let shape = self.shown.get(key);
        shape
            .and_then(|s| scene.item(s).map(|i| Rect::of(&i.mark)))
            .or_else(|| shape.and_then(|s| scene.theirs(s)))
            .or_else(|| self.piece(key).map(Piece::rect))
    }

    /// The room the whole diagram takes, shown or not.
    pub(crate) fn room(&self) -> Option<Rect> {
        self.pieces.iter().map(Piece::extent).reduce(Rect::union)
    }

    /// The names of what is planned and not on the board.
    pub(crate) fn hidden(&self, scene: &Scene) -> Vec<String> {
        self.pieces
            .iter()
            .filter(|p| !p.framing && self.status(&p.key, scene) == Status::Hidden)
            .map(|p| p.name.clone())
            .collect()
    }

    /// The names of what is on the board and is drawn or placed differently from the plan.
    pub(crate) fn stale(&self, scene: &Scene) -> Vec<String> {
        self.pieces
            .iter()
            .filter(|p| !p.framing && self.status(&p.key, scene) == Status::Stale)
            .map(|p| p.name.clone())
            .collect()
    }

    /// The diagram as it is now, in the plan language.
    pub(crate) fn text(&self, scene: &Scene) -> String {
        let now = |key: &str| {
            let status = self.status(key, scene);
            let words = self
                .shown
                .get(key)
                .filter(|_| status == Status::Theirs)
                .and_then(|shape| scene.words_of(shape))
                .filter(|words| {
                    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
                    self.piece(key)
                        .is_some_and(|p| flat(&p.mark.label) != flat(words))
                });
            Now {
                words,
                removed: status == Status::Removed,
                hidden: status == Status::Hidden,
            }
        };
        let mut text = write::write(&self.doc, &now);
        self.added(scene, &mut text);
        text
    }

    /// What the person drew among the diagram's parts, as lines of it.
    fn added(&self, scene: &Scene, text: &mut String) {
        let (Body::Flow(_) | Body::State(_)) = &self.doc.body else {
            return;
        };
        let Some(room) = self.room() else { return };
        let mine: BTreeMap<&str, &Piece> = self
            .pieces
            .iter()
            .filter_map(|p| Some((self.shown.get(&p.key)?.as_str(), p)))
            .collect();
        let things = scene.things();
        let id = |shape: &String| {
            mine.get(shape.as_str()).map_or_else(
                || {
                    things
                        .iter()
                        .find(|t| t.id == *shape && !t.kind.joins())
                        .map(|t| t.name.replace(|c: char| !c.is_alphanumeric(), "_"))
                },
                |p| p.key.split_once(':').map(|(_, id)| id.to_owned()),
            )
        };
        let state = matches!(self.doc.body, Body::State(_));
        for thing in things
            .iter()
            .filter(|t| !t.mine && !mine.contains_key(t.id.as_str()))
        {
            if thing.kind.joins() {
                let [Some(from), Some(to)] = &thing.ends else {
                    continue;
                };
                if !mine.contains_key(from.as_str()) && !mine.contains_key(to.as_str()) {
                    continue;
                }
                if let (Some(from), Some(to)) = (id(from), id(to)) {
                    let words = thing.text.clone().unwrap_or_default().replace('|', "/");
                    let line = match (words.is_empty(), state) {
                        (true, _) => format!("  {from} --> {to}  %% they drew this\n"),
                        (false, true) => format!("  {from} --> {to}: {words}  %% they drew this\n"),
                        (false, false) => {
                            format!("  {from} -->|{words}| {to}  %% they drew this\n")
                        }
                    };
                    text.push_str(&line);
                }
            } else if thing.kind.solid() && room.touches(thing.rect, 0.0) {
                let name = thing.name.replace(|c: char| !c.is_alphanumeric(), "_");
                let words = thing.name.replace('"', "'");
                let line = if state {
                    format!("  state \"{words}\" as {name}  %% they drew this\n")
                } else {
                    format!("  {name}[\"{words}\"]  %% they drew this\n")
                };
                text.push_str(&line);
            }
        }
    }

    /// What is odd about it as its kind of diagram.
    fn odd(&self) -> Vec<String> {
        match &self.doc.body {
            Body::Flow(g) => nodes::odd(g, false, false),
            Body::State(g) => nodes::odd(g, false, true),
            Body::Tables(g) => nodes::odd(g, true, false),
            Body::Sequence(s) => s
                .people
                .iter()
                .filter(|p| {
                    !s.events.iter().any(|e| match e {
                        Event::Message(m) => m.from == p.id || m.to == p.id,
                        _ => false,
                    })
                })
                .map(|p| format!("\"{}\" sends and gets no message", p.label))
                .collect(),
            Body::Grid(g) => {
                let width = g.columns.len();
                g.rows
                    .iter()
                    .filter(|r| width > 0 && r.cells.len() != width)
                    .map(|r| {
                        format!(
                            "the row \"{}\" does not have a cell for each column",
                            r.head
                        )
                    })
                    .collect()
            }
            Body::Timeline(_) | Body::Quadrants(_) | Body::Screen(_) | Body::Lists(_) => Vec::new(),
        }
    }

    /// Which promises a graph does not keep.
    fn broken(&self) -> Vec<promises::Broken> {
        match self.doc.body {
            Body::Flow(_) => promises::broken(&self.pieces, true),
            Body::State(_) | Body::Tables(_) => promises::broken(&self.pieces, false),
            _ => Vec::new(),
        }
    }

    /// The plan's faults, by the same checks as the board's, before anything is drawn.
    pub(crate) fn faults(&self) -> Vec<String> {
        let scene = sketch(&self.pieces);
        let things = scene.things();
        check(&things, None, &[])
            .into_iter()
            .map(|fault| fault.problem.what)
            .chain(
                crossings(&things, &[])
                    .into_iter()
                    .map(|(a, b)| format!("mild: the arrows \"{a}\" and \"{b}\" cross")),
            )
            .collect()
    }
}

/// Whether a piece is an area of a flowchart, drawn round its parts. The frames of other kinds
/// of diagram are drawn as planned.
pub(crate) fn is_area(key: &str) -> bool {
    key.starts_with("area:")
}

/// Whether a drawn mark is no longer what its piece asks for.
fn differs(piece: &Piece, drawn: &Mark) -> bool {
    let new = &piece.mark;
    let looks = new.label != drawn.label
        || new.count != drawn.count
        || new.rows != drawn.rows
        || new.form != drawn.form
        || new.colour != drawn.colour
        || new.dashed != drawn.dashed
        || new.head != drawn.head
        || new.tail != drawn.tail;
    // An arrow tied to its ends goes where they go.
    if piece.tied {
        return looks;
    }
    looks
        || (new.x, new.y, new.width, new.height) != (drawn.x, drawn.y, drawn.width, drawn.height)
        || new.points != drawn.points
        || new.with.len() != drawn.with.len()
        || new.with.iter().zip(&drawn.with).any(|(a, b)| {
            (a.x, a.y, a.width, a.height, &a.label) != (b.x, b.y, b.width, b.height, &b.label)
        })
}

/// The pieces as a board of their own, for the checks and the tests.
pub(crate) fn sketch(pieces: &[Piece]) -> Scene {
    let mut scene = Scene::default();
    for piece in pieces {
        let mut mark = piece.mark.clone();
        mark.name(&piece.key);
        if let Some([from, to]) = &piece.ends {
            mark.from = Some(from.clone());
            mark.to = Some(to.clone());
        }
        scene.draw(Item {
            mark,
            name: piece.name.clone(),
            sentence: 0,
            around: Vec::new(),
            diagram: Some(String::new()),
        });
        scene.put_inside(&piece.key, piece.holder.as_deref());
    }
    scene
}

/// What to ask about a plan before it is taken in, if anything.
pub(crate) fn question(text: &str) -> Option<Question> {
    nodes::question(&read::read(text).0)
}

fn arranged(doc: &Doc, origin: (f64, f64), was: &Was) -> Vec<Piece> {
    let mut pieces = match &doc.body {
        Body::Flow(g) => nodes::pieces(g, origin, was, true),
        Body::State(g) | Body::Tables(g) => nodes::pieces(g, origin, was, false),
        Body::Sequence(s) => sequence::pieces(s, origin, was),
        Body::Timeline(t) => charts::timeline(t, origin),
        Body::Grid(g) => charts::grid(g, origin),
        Body::Quadrants(q) => charts::quadrants(q, origin),
        Body::Screen(s) => charts::screen(s, origin),
        Body::Lists(l) => charts::lists(l, origin),
    };
    if let Some(title) = &doc.title
        && let Some(room) = pieces.iter().map(Piece::extent).reduce(Rect::union)
    {
        let words = geometry::wrap(title, 40);
        let (_, height) = geometry::room(&words, TITLE_FONT);
        let mark = piece::words(room.x, room.y - height - 24.0, &words, TITLE_FONT);
        let mut piece = Piece::new(TITLE_KEY.to_owned(), title.clone(), mark);
        piece.framing = true;
        pieces.insert(0, piece);
    }
    pieces
}

fn shift(pieces: &mut [Piece], dx: f64, dy: f64) {
    let (dx, dy) = (pixel(dx), pixel(dy));
    for piece in pieces {
        piece.mark = piece.mark.shifted(dx, dy);
    }
}

/// The diagrams of a call.
#[derive(Debug, Default, Clone)]
pub(crate) struct Book {
    pub(crate) diagrams: Vec<Diagram>,
    /// The one being talked about.
    focus: usize,
}

/// A piece in the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct At {
    pub(crate) diagram: usize,
    pub(crate) piece: usize,
}

impl Book {
    pub(crate) fn get(&self, name: &str) -> Option<usize> {
        let same = |a: &str| a.trim().eq_ignore_ascii_case(name.trim());
        self.diagrams
            .iter()
            .position(|d| same(&d.name) || d.piece(TITLE_KEY).is_some_and(|t| same(&t.name)))
    }

    /// A part was moved by hand to a place of the agent's choosing: the plan has it there now.
    pub(crate) fn moved_to(&mut self, shape: &str, mark: &Mark) {
        for diagram in &mut self.diagrams {
            let key = diagram
                .shown
                .iter()
                .find(|(_, s)| s.as_str() == shape)
                .map(|(key, _)| key.clone());
            if let Some(piece) = key.and_then(|k| diagram.pieces.iter_mut().find(|p| p.key == k)) {
                piece.mark = mark.clone();
                piece.mark.shape.clear();
                let (key, at) = (piece.key.clone(), piece.rect());
                diagram.pins.insert(key, at);
            }
        }
    }

    /// Changes where a part goes.
    pub(crate) fn replace(&mut self, diagram: usize, piece: &Piece) {
        if let Some(found) = self.diagrams.get_mut(diagram)
            && let Some(slot) = found.pieces.iter_mut().find(|p| p.key == piece.key)
        {
            slot.mark = piece.mark.clone();
        }
    }

    pub(crate) const fn focus_on(&mut self, diagram: usize) {
        self.focus = diagram;
    }

    /// The piece a shape on the board shows.
    /// Whether a plan's reason covers these two shapes.
    pub(crate) fn excused(&self, a: &str, b: &str) -> bool {
        self.diagrams.iter().any(|d| d.excuses(a, b))
    }

    pub(crate) fn shown_by(&self, shape: &str) -> Option<At> {
        self.diagrams.iter().enumerate().find_map(|(diagram, d)| {
            let (key, _) = d.shown.iter().find(|(_, s)| *s == shape)?;
            let piece = d.pieces.iter().position(|p| p.key == *key)?;
            Some(At { diagram, piece })
        })
    }

    /// The name of the diagram, the one being talked about first, that has something of the
    /// agent's on the board.
    fn drawn(&self, scene: &Scene) -> Option<String> {
        self.order(None)
            .into_iter()
            .filter_map(|at| self.diagrams.get(at))
            .find(|diagram| {
                diagram
                    .shown
                    .values()
                    .any(|shape| scene.item(shape).is_some())
            })
            .map(|diagram| diagram.name.clone())
    }

    /// The diagram that is on the board, and the room it takes, for new things with no place to
    /// go beside.
    pub(crate) fn drawn_room(&self, scene: &Scene) -> Option<(usize, Rect)> {
        let name = self.drawn(scene)?;
        let at = self.get(&name)?;
        Some((at, self.diagrams.get(at)?.room()?))
    }

    /// What the map of the board needs to know of the diagrams.
    pub(crate) fn plans(&self, scene: &Scene) -> Plans {
        let mut plans = Plans::default();
        for diagram in &self.diagrams {
            if matches!(
                diagram.doc.body,
                Body::Sequence(_)
                    | Body::Timeline(_)
                    | Body::Quadrants(_)
                    | Body::Grid(_)
                    | Body::Screen(_)
            ) {
                plans.listed.insert(diagram.name.clone());
            }
            for (key, shape) in &diagram.shown {
                let planned = diagram.piece(key).map(Piece::rect);
                let at = scene.item(shape).map(|item| Rect::of(&item.mark));
                if planned.zip(at).is_some_and(|(planned, at)| {
                    let ((x, y), (px, py)) = (at.centre(), planned.centre());
                    (x - px).abs() < STANDS && (y - py).abs() < STANDS
                }) {
                    plans.standing.insert(shape.clone());
                }
            }
        }
        plans
    }

    pub(crate) fn current(&self) -> Option<&Diagram> {
        self.diagrams.get(self.focus)
    }

    /// The diagrams, the one being talked about first, then the newest.
    fn order(&self, only: Option<usize>) -> Vec<usize> {
        only.map_or_else(
            || {
                std::iter::once(self.focus)
                    .chain((0..self.diagrams.len()).rev().filter(|&d| d != self.focus))
                    .filter(|&d| d < self.diagrams.len())
                    .collect()
            },
            |only| vec![only],
        )
    }

    /// The piece called `target`: by its name, then by another name it answers to.
    pub(crate) fn find(&self, target: &str, only: Option<usize>, scene: &Scene) -> Option<At> {
        // A name copied with its cell, as a plan lists it.
        let target = match target.trim().rsplit_once(" (") {
            Some((name, cell)) if cell.strip_suffix(')').and_then(Cells::read).is_some() => name,
            _ => target,
        };
        let wanted = target.trim().replace('→', "->").to_lowercase();
        let squeezed = |s: &str| s.to_lowercase().replace(" -> ", "->");
        let same = |s: &str| s.to_lowercase() == wanted || squeezed(s) == squeezed(&wanted);
        let order = self.order(only);
        let by = |test: &dyn Fn(&Diagram, &Piece) -> bool| {
            order.iter().find_map(|&d| {
                let diagram = self.diagrams.get(d)?;
                let piece = diagram.pieces.iter().position(|p| test(diagram, p))?;
                Some(At { diagram: d, piece })
            })
        };
        by(&|_, p| same(&p.name))
            .or_else(|| {
                // The next of them that isn't shown yet, when several answer to it.
                by(&|d, p| {
                    d.status(&p.key, scene) == Status::Hidden && p.aliases.iter().any(|a| same(a))
                })
            })
            .or_else(|| by(&|_, p| p.aliases.iter().any(|a| same(a))))
    }

    /// The diagram of the agent's whose parts a plan with a new name holds again, and which
    /// parts: two or more labels that are on the board in it, or half of its parts. That is the
    /// same diagram under another name, and no reason makes it another.
    fn copy_of(&self, scene: &Scene, planning: &Planning) -> Option<(String, Vec<String>)> {
        let (doc, _) = read::read(&planning.text);
        let (Body::Flow(graph) | Body::State(graph) | Body::Tables(graph)) = &doc.body else {
            return None;
        };
        let wanted: BTreeSet<String> = graph
            .nodes
            .iter()
            .map(|n| {
                n.label
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase()
            })
            .collect();
        self.diagrams.iter().find_map(|d| {
            let there: Vec<&Piece> = d
                .pieces
                .iter()
                .filter(|p| p.ends.is_none() && !p.framing)
                .filter(|p| d.shown.get(&p.key).is_some_and(|s| scene.item(s).is_some()))
                .collect();
            let same: Vec<String> = there
                .iter()
                .filter(|p| wanted.contains(&p.name.trim().to_lowercase()))
                .map(|p| p.name.clone())
                .collect();
            let copy = same.len() >= 2
                || (!same.is_empty() && same.len().saturating_mul(2) >= there.len());
            copy.then(|| (d.name.clone(), same))
        })
    }

    /// One diagram at a time: a new name needs a reason while one of the agent's is on the board.
    fn another_diagram(&self, scene: &Scene, planning: &Planning) -> Result<(), String> {
        if let Some((there, same)) = self.copy_of(scene, planning) {
            let same: Vec<String> = same.iter().map(|name| format!("\"{name}\"")).collect();
            return Err(format!(
                "refused: {} {} on the board already, in \"{there}\": plan that name again \
                 to add to it or change it. No reason lets it in as another diagram under a new \
                 name. Nothing was planned",
                same.join(", "),
                if same.len() == 1 { "is" } else { "are" },
            ));
        }
        let Some(there) = self.drawn(scene) else {
            return Ok(());
        };
        if planning
            .new_diagram_because
            .as_deref()
            .is_some_and(sentence)
        {
            return Ok(());
        }
        Err(format!(
            "refused: there is a diagram on the board already, \"{there}\": plan that name \
             again to change it, and show, move or erase what differs. Only if this really is \
             another diagram, plan again with new_diagram_because, a sentence saying why. \
             Nothing was planned"
        ))
    }

    /// A plan that nobody was asked to set out.
    #[cfg(test)]
    pub(crate) fn plan(&mut self, scene: &Scene, planning: &Planning) -> Result<Stock, String> {
        self.take_in(scene, planning, None)
    }

    /// Takes a plan in: lays it out, keeping what is there where it is, and says what it found.
    /// Nothing is drawn.
    pub(crate) fn take_in(
        &mut self,
        scene: &Scene,
        planning: &Planning,
        set_out: Option<Answer>,
    ) -> Result<Stock, String> {
        let name = planning.name.trim();
        if name.is_empty() {
            return Err("a diagram needs a name".to_owned());
        }
        let existing = self.get(name);
        if existing.is_none() && self.diagrams.len() >= MOST_DIAGRAMS {
            return Err("there are too many diagrams; change one of them".to_owned());
        }
        if existing.is_none() {
            self.another_diagram(scene, planning)?;
        }
        let (mut doc, skipped) = read::read(&planning.text);
        if planning.title.is_some() {
            doc.title.clone_from(&planning.title);
        }
        let old = existing.and_then(|d| self.diagrams.get(d));
        if doc.title.is_none() {
            doc.title = old
                .and_then(|d| d.doc.title.clone())
                .or_else(|| Some(name.to_owned()));
        }
        let mut pins = old.map_or_else(BTreeMap::new, |d| d.pins.clone());
        pins.extend(nodes::fixed(&doc));
        let mut was = old.map_or_else(Was::default, |d| was(d, scene));
        for (key, rect) in &pins {
            was.rects.insert(key.clone(), *rect);
        }
        was.pins.clone_from(&pins);
        was.set_out = set_out;
        let mut pieces = old.map_or_else(
            || self.fresh(scene, &doc, planning.place.as_ref(), &was),
            |old| again(old, &doc, &was),
        );
        let fresh = old.is_some_and(|old| tidied(old, &doc, scene, &was, &mut pieces));
        let gated = gate::gate(
            &gate::Case {
                book: self,
                scene,
                old,
                doc: &doc,
                name: old.map_or(name, |d| d.name.as_str()),
                reasons: &planning.reasons,
                was: &was,
            },
            gate::Laid {
                pieces,
                fresh,
                pins,
            },
        )?;
        let (pieces, fresh, pins) = (gated.laid.pieces, gated.laid.fresh, gated.laid.pins);
        let (excused, told) = (gated.excused, gated.told);
        let relaid = fresh || old.is_some_and(|d| d.relaid);
        let mut problems = skipped.told();
        let mut next = Diagram {
            name: old.map_or_else(|| name.to_owned(), |d| d.name.clone()),
            doc,
            pieces,
            shown: old.map_or_else(BTreeMap::new, |d| d.shown.clone()),
            pins,
            relaid,
            joined: old.map_or_else(BTreeSet::new, |d| d.joined.clone()),
            excused,
            spoken: old.map_or_else(BTreeSet::new, |d| d.spoken.clone()),
        };
        let mut stock = changes(old, &next, scene);
        problems.extend(told);
        problems.extend(next.odd());
        // What is still not as promised, which is only so where parts have to stay.
        let found = next.broken();
        if !found.is_empty() {
            let which: Vec<&str> = found.iter().take(3).map(|b| b.what.as_str()).collect();
            problems.push(format!(
                "{} places are cluttered or crossed, as keeping what is on the board allows no \
                 better: {}",
                found.len(),
                which.join("; ")
            ));
        }
        let mut rules: BTreeMap<&str, usize> = BTreeMap::new();
        for one in &found {
            let count = rules.entry(one.rule).or_default();
            *count = count.saturating_add(1);
        }
        stock.broke = rules.into_iter().collect();
        problems.extend(next.faults().into_iter().take(6));
        // Gone pieces keep their shapes on the board until they are erased.
        let keys: BTreeSet<String> = next.pieces.iter().map(|p| p.key.clone()).collect();
        next.shown.retain(|key, _| keys.contains(key));
        stock.problems = problems;
        stock.relaid = fresh;
        listed(&next, old, &mut stock);
        self.focus = if let Some(at) = existing
            && let Some(slot) = self.diagrams.get_mut(at)
        {
            *slot = next;
            at
        } else {
            self.diagrams.push(next);
            self.diagrams.len().saturating_sub(1)
        };
        Ok(stock)
    }

    /// A new diagram, laid out and put where there is room for it.
    fn fresh(&self, scene: &Scene, doc: &Doc, place: Option<&Place>, was: &Was) -> Vec<Piece> {
        let mut pieces = arranged(doc, (0.0, 0.0), was);
        // With parts put in cells, those say where the diagram is.
        if was.pins.is_empty()
            && let Some(room) = pieces.iter().map(Piece::extent).reduce(Rect::union)
        {
            let at = self.spot(scene, place, (room.width, room.height));
            // By whole cells, so that what sits in cells still does.
            let cells = |far: f64, cell: f64| (far / cell).ceil() * cell;
            shift(
                &mut pieces,
                cells(at.0 - room.x, CELL.0),
                cells(at.1 - room.y, CELL.1),
            );
        }
        pieces
    }

    /// The room things take that a diagram called `name` has to stand clear of.
    fn taken(&self, scene: &Scene, name: &str) -> Vec<Rect> {
        scene
            .things()
            .into_iter()
            .filter(|t| t.diagram.as_deref() != Some(name) && !t.kind.joins())
            .map(|t| t.rect)
            .chain(
                self.diagrams
                    .iter()
                    .filter(|d| d.name != name)
                    .filter_map(Diagram::room),
            )
            .collect()
    }

    /// Where the top left of a new diagram goes.
    fn spot(&self, scene: &Scene, place: Option<&Place>, need: (f64, f64)) -> (f64, f64) {
        let taken: Vec<Rect> = scene
            .things()
            .into_iter()
            .map(|t| t.rect)
            .chain(self.diagrams.iter().filter_map(Diagram::room))
            .collect();
        let all = taken.iter().copied().reduce(Rect::union);
        let anchor = place.and_then(|place| {
            let rect = self
                .get(&place.of)
                .and_then(|d| self.diagrams.get(d))
                .and_then(Diagram::room)
                .or_else(|| {
                    let at = self.find(&place.of, None, scene)?;
                    let diagram = self.diagrams.get(at.diagram)?;
                    diagram.place(&diagram.pieces.get(at.piece)?.key, scene)
                })
                .or_else(|| scene.find(&place.of).map(|t| t.rect))?;
            Some((place.side, rect))
        });
        // A cell is where it goes, whatever is there; the plan's problems say what it covers.
        if let Some(cells) = place
            .filter(|p| p.side == Side::At)
            .and_then(|p| Cells::read(&p.of))
        {
            let cell = cells.rect();
            return (cell.x + SPARE.0 / 2.0, cell.y + SPARE.1 / 2.0);
        }
        // A diagram stands an empty cell from whatever else is there.
        let free = |x: f64, y: f64| {
            let room = Rect::new(
                x - CELL.0 + 1.0,
                y - CELL.1 + 1.0,
                CELL.0.mul_add(2.0, need.0 - 2.0),
                CELL.1.mul_add(2.0, need.1 - 2.0),
            );
            !taken.iter().any(|t| t.shared(room) > 0.0)
        };
        match (anchor, all) {
            (Some((side, rect)), Some(all)) => {
                let (x, y) = if side == Side::Below {
                    (rect.x, rect.bottom() + CELL.1)
                } else {
                    (rect.right() + CELL.0, rect.y)
                };
                if free(x, y) {
                    (x, y)
                } else if side == Side::Below {
                    (x, all.bottom() + CELL.1)
                } else {
                    (all.right() + CELL.0, y)
                }
            }
            (None, Some(all)) => {
                // Keeps the whole board roughly as wide as a screen.
                if all.width + need.0 > (all.height.max(need.1)) * 1.8 {
                    (all.x, all.bottom() + CELL.1)
                } else {
                    (all.right() + CELL.0, all.y)
                }
            }
            (_, None) => FIRST,
        }
    }
}

/// What the answer to a plan lists: what is new to show (a changed plan lists only that, not all
/// it had), and the cell of each part.
fn listed(next: &Diagram, old: Option<&Diagram>, stock: &mut Stock) {
    stock.order = next
        .pieces
        .iter()
        .filter(|p| !p.framing)
        .filter(|p| old.is_none_or(|old| old.piece(&p.key).is_none()))
        .map(|p| p.name.clone())
        .collect();
    stock.name.clone_from(&next.name);
    stock.cells = next
        .pieces
        .iter()
        .filter(|p| !p.framing && p.ends.is_none())
        .map(|p| (p.name.clone(), cells_of(p.rect()).name()))
        .collect();
}

/// Whether the change joins things that were there in another way than before.
fn rewired(old: &Diagram, pieces: &[Piece]) -> bool {
    pieces.iter().any(|p| {
        p.ends.as_ref().is_some_and(|ends| {
            old.piece(&p.key).is_none() && ends.iter().all(|end| old.piece(end).is_some())
        })
    })
}

/// How many of the parts of a changed plan are new, when that is more than a third of what
/// there was; or how many arrows cross that did not before.
fn much_changed(old: &Diagram, pieces: &[Piece]) -> bool {
    let part = |p: &&Piece| p.ends.is_none() && !p.framing;
    let was = old.pieces.iter().filter(part).count();
    let new = pieces
        .iter()
        .filter(part)
        .filter(|p| old.piece(&p.key).is_none())
        .count();
    let crossed = |pieces: &[Piece]| crossings(&sketch(pieces).things(), &[]).len();
    // One crossing more or two, or one part more, is not worth moving everything for.
    new.saturating_mul(3) > was
        || (new > 1 && crossed(pieces) > crossed(&old.pieces).saturating_add(2))
}

/// Keeping places is only good while the picture stays clean. After a change that adds a lot, or
/// that would tangle the arrows, the diagram is laid out afresh, keeping only what the person
/// moved and what was put in cells. Says whether it was.
fn tidied(old: &Diagram, doc: &Doc, scene: &Scene, was: &Was, pieces: &mut Vec<Piece>) -> bool {
    // Only a graph is laid out; everything else follows its order anyway.
    if !matches!(doc.body, Body::Flow(_) | Body::State(_) | Body::Tables(_)) {
        return false;
    }
    // Another way for the graph to run: keeping every part where it is would change nothing.
    if way(&old.doc).is_some_and(|was| way(doc).is_some_and(|now| was != now)) {
        *pieces = again(old, doc, &gate::held(old, scene, was, None));
        return true;
    }
    let worse = rewired(old, pieces) && tangle(pieces, doc) > tangle(&old.pieces, doc);
    let large = much_changed(old, pieces);
    // One part more may leave a diagram that fitted too long to read, and it can then be folded.
    let outgrown = !large && !worse && open(doc) && fits(&old.pieces) && !fits(pieces);
    if !large && !worse && !outgrown {
        return false;
    }
    let fresh = again(old, doc, &gate::held(old, scene, was, None));
    let folds = outgrown && fresh.iter().any(|p| p.row.is_some());
    if large || folds || (!outgrown && tangle(&fresh, doc) < tangle(pieces, doc)) {
        *pieces = fresh;
        return true;
    }
    false
}

/// Which way a graph reads, across or down, when it is a graph.
const fn way(doc: &Doc) -> Option<doc::Direction> {
    match &doc.body {
        Body::Flow(graph) | Body::State(graph) | Body::Tables(graph) => Some(graph.direction),
        _ => None,
    }
}

/// Whether it is a graph without areas, the kind that can be folded into rows.
const fn open(doc: &Doc) -> bool {
    matches!(&doc.body, Body::Flow(g) | Body::State(g) | Body::Tables(g) if g.areas.is_empty())
}

/// Whether all of a diagram's parts and arrows can be shown on a screen and read.
fn fits(pieces: &[Piece]) -> bool {
    score::of(pieces.iter().filter(|p| !p.framing)).readable()
}

/// How tangled a graph is: arrows that cross count most, then those that go against the way it
/// reads, then those that bend.
fn tangle(pieces: &[Piece], doc: &Doc) -> usize {
    let (Body::Flow(graph) | Body::State(graph) | Body::Tables(graph)) = &doc.body else {
        return 0;
    };
    let crossed = crossings(&sketch(pieces).things(), &[]).len();
    let ways: Vec<_> = pieces
        .iter()
        .filter(|p| p.ends.is_some())
        // Points added for the words are on the straight line, and are no bends.
        .map(|p| route::straighten(&path_of(&p.mark)))
        .collect();
    let backward = ways
        .iter()
        .filter_map(|way| way.first().zip(way.last()))
        .filter(|(from, to)| match graph.direction {
            doc::Direction::Right => to.0 < from.0 - 20.0,
            doc::Direction::Left => to.0 > from.0 + 20.0,
            doc::Direction::Down => to.1 < from.1 - 20.0,
            doc::Direction::Up => to.1 > from.1 + 20.0,
        })
        .count();
    let bent = ways.iter().filter(|way| way.len() > 2).count();
    crossed
        .saturating_mul(10)
        .saturating_add(backward.saturating_mul(5))
        .saturating_add(bent)
}

/// A changed plan of a diagram that is there, laid out from where its parts are.
fn again(old: &Diagram, doc: &Doc, was: &Was) -> Vec<Piece> {
    let origin = old
        .pieces
        .iter()
        .filter(|p| p.key != TITLE_KEY)
        .map(Piece::extent)
        .reduce(Rect::union)
        .map_or(FIRST, |r| (r.x, r.y));
    arranged(doc, origin, was)
}

/// Where each part of a diagram is now, and what else is on the board.
fn was(diagram: &Diagram, scene: &Scene) -> Was {
    let shapes: BTreeSet<&str> = diagram.shown.values().map(String::as_str).collect();
    let rects = diagram
        .pieces
        .iter()
        .filter(|p| p.ends.is_none() && diagram.status(&p.key, scene) != Status::Removed)
        .filter_map(|p| Some((p.key.clone(), diagram.place(&p.key, scene)?)))
        .collect();
    let theirs = scene
        .things()
        .into_iter()
        .filter(|t| !t.mine && !t.kind.joins() && !shapes.contains(t.id.as_str()))
        .map(|t| t.rect)
        .collect();
    let rows = diagram
        .pieces
        .iter()
        .filter_map(|p| Some((p.key.clone(), p.row?)))
        .collect();
    let in_place = |key: &String| {
        let planned = diagram.piece(key).map(Piece::rect);
        planned.is_some() && planned == diagram.place(key, scene)
    };
    let ways = diagram
        .pieces
        .iter()
        .filter(|p| {
            p.ends
                .as_ref()
                .is_some_and(|ends| ends.iter().all(in_place))
        })
        .map(|p| {
            let way = nodes::Way {
                path: path_of(&p.mark),
                label: p.mark.label.clone(),
            };
            (p.key.clone(), way)
        })
        .collect();
    Was {
        rects,
        theirs,
        pins: BTreeMap::new(),
        rows,
        ways,
        set_out: None,
    }
}

/// What a changed plan did, by name.
fn changes(old: Option<&Diagram>, new: &Diagram, scene: &Scene) -> Stock {
    let mut stock = Stock::default();
    let Some(old) = old else {
        return stock;
    };
    for piece in new.pieces.iter().filter(|p| !p.framing) {
        match old.piece(&piece.key) {
            None => stock.new.push(piece.name.clone()),
            Some(before) => {
                let looks = before.mark.label != piece.mark.label
                    || before.mark.count != piece.mark.count
                    || before.mark.rows != piece.mark.rows
                    || before.mark.form != piece.mark.form
                    || before.mark.colour != piece.mark.colour
                    || before.mark.dashed != piece.mark.dashed;
                let on_board = old.status(&piece.key, scene) != Status::Hidden;
                if looks {
                    stock.changed.push(piece.name.clone());
                } else if on_board && !piece.tied && before.rect() != piece.rect() {
                    stock.moved.push(piece.name.clone());
                }
            }
        }
    }
    for piece in old.pieces.iter().filter(|p| !p.framing) {
        if new.piece(&piece.key).is_none() && old.status(&piece.key, scene) != Status::Hidden {
            stock.gone.push(piece.name.clone());
        }
    }
    stock
}

#[cfg(test)]
pub(crate) mod tests;
