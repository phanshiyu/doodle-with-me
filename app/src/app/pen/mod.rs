//! Turns "a box called Queue, right of API" into strokes with places and times.
//!
//! This file knows what belongs together: names, who is inside whom, what joins what. Where things
//! go is `spots` for one thing and `app::layout` for a diagram, which also knows the way arrows take.

use crate::domain::page::{Colour, Kind, Mark, Stroke, Word};
use crate::domain::talk::{BULLET, Edit, Place, STRUCK, Side, Want, Wanted};
use crate::scene::{
    Act, CELL, Cells, Item, Point, Rect, Scene, Thing, ThingKind, check, path_of, pixel,
};

use crate::app::layout::route::{self, End};
use crate::app::layout::{Book, Diagram, SHAPE_GAP, STANDS, list_size, unwrap_row, wrap_row};
use spots::World;

mod faults;
mod recheck;
mod report;
mod room;
mod show;
mod spots;
mod theirs;

/// The widest a list gets before its long lines wrap.
const WIDEST_LIST: f64 = 460.0;
/// The furthest a thing may be from what it was said to be near.
const NEAR: f64 = 220.0;

const fn said(side: Side) -> &'static str {
    match side {
        Side::RightOf => "right of",
        Side::LeftOf => "left of",
        Side::Above => "above",
        _ => "below",
    }
}

const fn layout_gap() -> f64 {
    spots::GAP_X / 2.0
}

pub(crate) use faults::{Refused, attempt, check_call};
pub(crate) use recheck::recheck;
pub(crate) use report::Before;

/// The most things one sentence draws.
pub(crate) const MOST_SHOWN: usize = 3;

/// A stroke waiting for the voice to say when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planned {
    /// The stroke's `shape`.
    pub(crate) shape: String,
    /// Which word of the sentence to start on.
    word: Option<usize>,
    on_word: Option<String>,
}

impl Planned {
    /// A stroke that goes on at once, with no word to wait for.
    pub(crate) const fn at_once(shape: String) -> Self {
        Self {
            shape,
            word: None,
            on_word: None,
        }
    }
}

/// What `name` stands for when it is a letter of the map, and nothing is called so: a name
/// comes before a letter.
fn lettered(scene: &Scene, book: &Book, name: &str) -> Option<Thing> {
    let same = |other: &str| other.trim().eq_ignore_ascii_case(name.trim());
    let called = scene.things().iter().any(|t| same(&t.name))
        || book
            .diagrams
            .iter()
            .any(|d| d.pieces.iter().any(|p| same(&p.name)));
    (!called).then(|| scene.lettered(name)).flatten()
}

/// The wants with names in place of letters, so that all that is said of them is in names. A
/// letter stays where the name would mean something else too.
pub(crate) fn spoken(scene: &Scene, book: &Book, wants: Vec<Want>) -> Vec<Want> {
    let things = scene.things();
    let say = |name: &mut String| {
        let Some(found) = lettered(scene, book, name) else {
            return;
        };
        let shared = things
            .iter()
            .filter(|t| t.name.eq_ignore_ascii_case(&found.name))
            .count();
        let planned = book
            .find(&found.name, None, scene)
            .and_then(|at| {
                let diagram = book.diagrams.get(at.diagram)?;
                diagram.shape(&diagram.pieces.get(at.piece)?.key)
            })
            .is_some_and(|shape| shape != found.id);
        if shared == 1 && !planned {
            *name = found.name;
        }
    };
    let beside = |place: &mut Option<Place>| {
        if let Some(place) = place.as_mut().filter(|p| p.side != Side::At) {
            say(&mut place.of);
        }
    };
    wants
        .into_iter()
        .map(|mut want| {
            match &mut want.wanted {
                Wanted::Thing { place, .. }
                | Wanted::Path { place, .. }
                | Wanted::List { place, .. } => beside(place),
                Wanted::Link { from, to, .. } => {
                    say(from);
                    say(to);
                }
                Wanted::Ring { around: all, .. } | Wanted::Tidy { targets: all } => {
                    all.iter_mut().for_each(say);
                }
                Wanted::Move { target, place, .. } => {
                    say(target);
                    beside(place);
                }
                Wanted::Erase { target }
                | Wanted::Line { target, .. }
                | Wanted::Reword { target, .. }
                | Wanted::Recolour { target, .. }
                | Wanted::Count { target, .. }
                | Wanted::Show { target, .. } => say(target),
            }
            want
        })
        .collect()
}

/// A word the way it is compared: letters and digits only.
fn bare(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// Where the word or words stand in the sentence.
fn find(words: &[String], wanted: &str) -> Option<usize> {
    let wanted: Vec<String> = wanted
        .split_whitespace()
        .map(bare)
        .filter(|w| !w.is_empty())
        .collect();
    if wanted.is_empty() {
        return None;
    }
    words
        .windows(wanted.len())
        .position(|window| window == wanted.as_slice())
}

/// What is wanted of one sentence, being worked out.
struct Plan<'a, N> {
    scene: &'a mut Scene,
    book: &'a mut Book,
    /// How many of the sentence's things have been drawn.
    drawn: usize,
    /// There are no words with this drawing.
    silent: bool,
    sentence: u64,
    notes: Vec<String>,
    /// The strokes asked for by the want at hand.
    made: Vec<String>,
    next: N,
    /// The words of this sentence's later wants, for sizing what they go into.
    later: &'a [Want],
    /// What the thing being placed is being put inside.
    into: Option<String>,
    /// The diagram what is being placed belongs to, whose room it may stand in.
    of: Option<usize>,
    /// The person asked for this, so it may be done to what is theirs.
    asked: bool,
}

fn mark(shape: String, kind: Kind, at: Rect, label: &str, colour: Colour) -> Mark {
    Mark {
        shape,
        x: pixel(at.x),
        y: pixel(at.y),
        width: pixel(at.width),
        height: pixel(at.height),
        label: label.to_owned(),
        ..Mark::new(kind, colour)
    }
}

/// Gives a mark its way along `path`, keeping everything else.
fn along(mut mark: Mark, path: &[Point]) -> Mark {
    let Some(&(x, y)) = path.first() else {
        return mark;
    };
    let bounds = Rect::around(path).unwrap_or_else(|| Rect::new(x, y, 0.0, 0.0));
    mark.x = pixel(x);
    mark.y = pixel(y);
    mark.width = pixel(bounds.width);
    mark.height = pixel(bounds.height);
    mark.points = path
        .iter()
        .map(|(px, py)| [pixel(px - x), pixel(py - y)])
        .collect();
    mark
}

const fn end(thing: &Thing) -> End {
    End {
        rect: thing.rect,
        kind: thing.kind,
    }
}

/// Whether a thing stands where the plan has it, near enough for the planned way to hold: a
/// stack reaches a little past its place.
fn stands(at: Option<Rect>, planned: Option<Rect>) -> bool {
    at.zip(planned).is_some_and(|(at, planned)| {
        let ((x, y), (px, py)) = (at.centre(), planned.centre());
        (x - px).abs() < STANDS && (y - py).abs() < STANDS
    })
}

/// The way an arrow takes when what it joins has moved or grown: square cornered if it was, as
/// the arrows of a diagram with areas are.
fn way_between(things: &[Thing], a: &Thing, b: &Thing, old: &Mark) -> Vec<Point> {
    let around = blockers(things, a, b);
    let square = path_of(old)
        .windows(2)
        .all(|w| matches!(w, [p, q] if (p.0 - q.0).abs() < 2.0 || (p.1 - q.1).abs() < 2.0));
    square
        .then(|| route::square(a.rect, b.rect, &around))
        .flatten()
        .unwrap_or_else(|| route::route(end(a), end(b), &around, false))
}

/// Whether a thing takes room that others should leave alone.
const fn takes_room(kind: ThingKind) -> bool {
    kind.solid()
        || matches!(
            kind,
            ThingKind::Drawing | ThingKind::Path | ThingKind::Frame
        )
}

/// What a thing drawn at the top level has to keep clear of.
fn world(things: &[Thing], but: &[String]) -> World {
    let mut world = World::default();
    for thing in things {
        if but.contains(&thing.id) {
            continue;
        }
        if thing.kind.joins() {
            world.lines.push(thing.path.clone());
        } else if takes_room(thing.kind) {
            world.solid.push(thing.rect);
        }
    }
    world
}

/// How far apart two places are, edge to edge.
fn far(spot: Rect, from: Rect) -> f64 {
    let across = (spot.x - from.right()).max(from.x - spot.right()).max(0.0);
    let down = (spot.y - from.bottom())
        .max(from.y - spot.bottom())
        .max(0.0);
    across.hypot(down)
}

/// What is inside a thing comes along when it moves; and that, with the arrows on it, which are
/// routed afresh, is not in its way.
fn comes_along(things: &[Thing], moving: &Thing) -> (Vec<String>, Vec<String>) {
    let held: Vec<String> = things
        .iter()
        .filter(|t| t.inside.contains(&moving.id))
        .map(|t| t.id.clone())
        .collect();
    let mut but = held.clone();
    but.push(moving.id.clone());
    but.extend(
        things
            .iter()
            .filter(|t| {
                t.ends
                    .iter()
                    .flatten()
                    .any(|end| *end == moving.id || held.contains(end))
            })
            .map(|t| t.id.clone()),
    );
    (held, but)
}

/// What to say of the person's things that lie in a box of the agent's that is moving.
fn left_behind(things: &[Thing], moving: &Thing) -> Option<String> {
    let theirs: Vec<String> = things
        .iter()
        .filter(|t| moving.titled && !t.mine && moving.rect.contains(t.rect))
        .map(|t| format!("\"{}\"", t.name))
        .collect();
    (!theirs.is_empty())
        .then(|| format!("{} is theirs and stays where it was", theirs.join(" and ")))
}

/// Whether `outer` holds `inner`: the inner was put there, or it lies in a frame of the person's.
fn holds(outer: &Thing, inner: &Thing) -> bool {
    inner.inside.contains(&outer.id)
        || (!outer.mine && outer.hollow && outer.kind.solid() && outer.rect.contains(inner.rect))
}

/// The things an arrow between `from` and `to` should not cross. What holds one of them may be
/// crossed.
fn blockers(things: &[Thing], from: &Thing, to: &Thing) -> Vec<Rect> {
    things
        .iter()
        .filter(|t| takes_room(t.kind) && t.id != from.id && t.id != to.id)
        .filter(|t| !holds(t, from) && !holds(t, to))
        .map(|t| t.rect)
        .collect()
}

/// What holds `thing`: what it was put inside, or else the smallest larger frame of the person's
/// round it.
fn holder<'a>(things: &'a [Thing], thing: &Thing) -> Option<&'a Thing> {
    let area = |t: &Thing| t.rect.width * t.rect.height;
    thing
        .inside
        .first()
        .and_then(|parent| things.iter().find(|t| t.id == *parent))
        .or_else(|| {
            things
                .iter()
                .filter(|t| !t.mine && holds(t, thing) && area(t) > area(thing))
                .min_by(|a, b| area(a).total_cmp(&area(b)))
        })
}

impl<N: FnMut() -> String> Plan<'_, N> {
    /// A name nothing on the board has yet.
    fn name(&mut self, wanted: &str) -> String {
        let things = self.scene.things();
        let taken = |name: &str| things.iter().any(|t| t.name.eq_ignore_ascii_case(name));
        if !taken(wanted) {
            return wanted.to_owned();
        }
        let free = (2..1_000)
            .map(|n| format!("{wanted} {n}"))
            .find(|name| !taken(name))
            .unwrap_or_else(|| wanted.to_owned());
        self.notes.push(format!(
            "there was already a \"{wanted}\", so the new one is called \"{free}\""
        ));
        free
    }

    fn missed(&mut self, what: &str, why: &str) {
        self.scene.miss(what, why);
        // It is said in this answer, so a look needn't say it again.
        self.scene.name_missed(what);
        self.notes.push(format!("\"{what}\" was not drawn: {why}"));
    }

    /// A change that can't be made. Nothing is missing from the board for it, so it is only said.
    fn refuse(&mut self, what: &str, why: &str) {
        self.notes.push(format!("\"{what}\" was not done: {why}"));
    }

    /// The diagram a new thing belongs to: the one with what it is put beside, or with the other
    /// end of an arrow this sentence draws to it.
    fn belongs(&self, called: &[&str], beside: Option<&Place>) -> Option<usize> {
        let same = |name: &str| called.iter().any(|c| c.eq_ignore_ascii_case(name));
        let joined = self.later.iter().filter_map(|want| match &want.wanted {
            Wanted::Link { from, to, .. } if same(from) => Some(to.as_str()),
            Wanted::Link { from, to, .. } if same(to) => Some(from.as_str()),
            _ => None,
        });
        beside
            .filter(|place| place.side != Side::At)
            .map(|place| place.of.as_str())
            .into_iter()
            .chain(joined)
            .filter_map(|name| self.resolve(name))
            .find_map(|thing| self.book.diagrams.iter().position(|d| d.holds(&thing.id)))
    }

    /// Makes a shape part of the diagram it belongs to.
    fn join(&mut self, shape: &str) {
        if let Some(diagram) = self.of.and_then(|i| self.book.diagrams.get_mut(i)) {
            diagram.join(shape);
        }
    }

    /// What a name means: a part of a diagram first, the one being talked about before the
    /// others, then anything on the board.
    fn resolve(&self, name: &str) -> Option<Thing> {
        if let Some(found) = lettered(self.scene, self.book, name) {
            return Some(found);
        }
        let planned = self.book.find(name, None, self.scene).and_then(|at| {
            let diagram = self.book.diagrams.get(at.diagram)?;
            let shape = diagram.shape(&diagram.pieces.get(at.piece)?.key)?;
            self.scene.things().into_iter().find(|t| t.id == shape)
        });
        planned.or_else(|| self.scene.find(name))
    }

    fn known(&mut self, name: &str, what: &str) -> Option<Thing> {
        let found = self.resolve(name);
        if found.is_none() {
            let why = format!("there is nothing called \"{name}\"; look shows the names");
            self.missed(what, &why);
        }
        found
    }

    fn add(&mut self, mark: Mark, name: String, around: Vec<String>) {
        if self.scene.full() {
            self.missed(&name, "the board is full; erase something first");
            return;
        }
        self.made.push(mark.shape.clone());
        self.scene.draw(Item {
            mark,
            name,
            sentence: self.sentence,
            around,
            diagram: None,
        });
    }

    /// The size of a new shape: larger when this sentence also puts things inside it.
    fn size(&self, kind: Kind, label: &str, name: &str) -> (f64, f64, bool) {
        let (width, height) = spots::size(kind, label);
        let children: Vec<(f64, f64)> = self
            .later
            .iter()
            .filter_map(|want| match &want.wanted {
                Wanted::Thing {
                    kind,
                    label,
                    place: Some(place),
                    ..
                } if place.side == Side::Inside && place.of.eq_ignore_ascii_case(name) => {
                    Some(spots::size(*kind, label))
                }
                _ => None,
            })
            .collect();
        if children.is_empty() || kind != Kind::Box {
            return (width, height, false);
        }
        let widest = children.iter().map(|c| c.0).fold(0.0, f64::max);
        let tallest = children.iter().map(|c| c.1).fold(0.0, f64::max);
        let count = u8::try_from(children.len()).unwrap_or(u8::MAX);
        let columns = if count > 3 { 2.0 } else { f64::from(count) };
        let rows = (f64::from(count) / columns).ceil();
        let wide = columns.mul_add(
            widest + spots::BETWEEN,
            2.0_f64.mul_add(spots::EDGE, -spots::BETWEEN),
        );
        let tall = rows.mul_add(
            tallest + spots::BETWEEN,
            spots::TITLE + spots::EDGE - spots::BETWEEN,
        );
        (width.max(wide), height.max(tall), true)
    }

    /// What a loose thing has to keep off: the things there, and each diagram by an empty cell.
    fn world(&self, things: &[Thing], but: &[String]) -> World {
        let mut world = world(things, but);
        world.kept_off = self.diagram_rooms();
        world
    }

    /// Each diagram, and each loose thing that has joined one, with an empty cell all round it.
    /// What belongs to a diagram is not kept off that one.
    fn diagram_rooms(&self) -> Vec<Rect> {
        let others = || {
            self.book
                .diagrams
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != self.of)
                .map(|(_, diagram)| diagram)
        };
        let joined = others()
            .flat_map(Diagram::joined)
            .filter_map(|shape| self.scene.item(shape))
            .map(|item| Rect::of(&item.mark));
        others()
            .filter_map(Diagram::room)
            .chain(joined)
            .map(|room| {
                Rect::new(
                    room.x - CELL.0,
                    room.y - CELL.1,
                    CELL.0.mul_add(2.0, room.width),
                    CELL.1.mul_add(2.0, room.height),
                )
            })
            .collect()
    }

    /// Where a new shape of this size goes, growing what it goes into if need be.
    fn spot(&mut self, size: (f64, f64), place: Option<&Place>, what: &str, gap: f64) -> Rect {
        self.into = None;
        if let Some(place) = place.filter(|p| p.side == Side::At) {
            return self.at_cells(size, &place.of, what, &[]);
        }
        let anchor = place.and_then(|place| {
            let found = self.resolve(&place.of);
            if found.is_none() {
                self.notes.push(format!(
                    "there is nothing called \"{}\" on the board, so \"{what}\" went after your last one",
                    place.of
                ));
            }
            found.map(|thing| (place.side, thing))
        });
        let things = self.scene.things();
        let Some((way, anchor)) = anchor else {
            // With no place, a new thing goes next to the diagram on the board, not far off.
            if let Some((at, room)) = self.book.drawn_room(self.scene) {
                // It belongs to it, so the room kept round a diagram is not kept from it.
                self.of = Some(at);
                return spots::beside(size, Side::Below, room, gap, &self.world(&things, &[]));
            }
            let last = self
                .scene
                .items()
                .iter()
                .rev()
                .find(|item| {
                    !item.mark.kind.joins()
                        && item.mark.kind != Kind::Ring
                        && !self.scene.erasing(&item.mark.shape)
                })
                .map(|item| Rect::of(&item.mark));
            return spots::after(size, last, &self.world(&things, &[]));
        };
        match way {
            // Where they drew is where they mean.
            Side::Inside if anchor.kind == ThingKind::Drawing => {
                let (cx, cy) = anchor.rect.centre();
                Rect::new(cx - size.0 / 2.0, cy - size.1 / 2.0, size.0, size.1)
            }
            Side::Inside if anchor.kind == ThingKind::Box => self.inside(size, &anchor, what),
            Side::Inside => {
                self.notes.push(format!(
                    "only a box can hold things, so \"{what}\" went under \"{}\"",
                    anchor.name
                ));
                let things = self.scene.things();
                spots::beside(
                    size,
                    Side::Below,
                    anchor.rect,
                    gap,
                    &self.world(&things, &[]),
                )
            }
            Side::Over => anchor.rect,
            _ => {
                let (way, crowded) = self.nearest_side(size, way, &anchor, gap, what);
                // Next to something that is in a container means inside it as well.
                let holder = holder(&things, &anchor).cloned();
                let but: Vec<String> = holder.iter().map(|h| h.id.clone()).collect();
                let spot = spots::beside(size, way, anchor.rect, gap, &self.world(&things, &but));
                // No side has room near: the agent's own things make way, if that is enough.
                if crowded {
                    if holder.is_none()
                        && let Some(opened) = self.make_way(size, way, &anchor, gap, what)
                    {
                        return opened;
                    }
                    self.notes.push(format!(
                        "there is no room near \"{}\", so \"{what}\" is far from it; move something first",
                        anchor.name
                    ));
                } else if spot != spots::beside(size, way, anchor.rect, gap, &World::default()) {
                    self.notes.push(format!(
                        "no room right there, so \"{what}\" went a little further from \"{}\"",
                        anchor.name
                    ));
                }
                if let Some(holder) = holder.filter(|h| h.titled || h.kind == ThingKind::Box) {
                    let grown = holder.rect.union(spot.grown(spots::EDGE));
                    if !holder.rect.contains(spot) && !self.grow(&holder, grown) {
                        return self.inside(size, &holder, what);
                    }
                    self.into = Some(holder.id);
                }
                spot
            }
        }
    }

    /// The side asked for, unless there is no room near on it and another side has some: near
    /// something means near it.
    fn nearest_side(
        &mut self,
        size: (f64, f64),
        asked: Side,
        anchor: &Thing,
        gap: f64,
        what: &str,
    ) -> (Side, bool) {
        let things = self.scene.things();
        let far = |way: Side| {
            let spot = spots::beside(size, way, anchor.rect, gap, &self.world(&things, &[]));
            far(spot, anchor.rect)
        };
        // More than a cell or so away is not near.
        if far(asked) <= NEAR {
            return (asked, false);
        }
        let other = [Side::Below, Side::RightOf, Side::Above, Side::LeftOf]
            .into_iter()
            .filter(|way| far(*way) <= NEAR)
            .min_by(|a, b| far(*a).total_cmp(&far(*b)));
        if let Some(other) = other {
            self.notes.push(format!(
                "there is no room {} \"{}\", so \"{what}\" went {} it",
                said(asked),
                anchor.name,
                said(other)
            ));
            (other, false)
        } else {
            (asked, true)
        }
    }

    /// Where a thing goes on the grid: the cells asked for, or the nearest free ones, never
    /// over what is there. `but` are the things that are about to move.
    fn at_cells(&mut self, size: (f64, f64), asked: &str, what: &str, but: &[String]) -> Rect {
        let Some(cells) = Cells::read(asked) else {
            self.notes.push(format!(
                "\"{asked}\" is not a cell, such as C2 or C2:E4, so \"{what}\" went after your last one"
            ));
            return self.spot(size, None, what, spots::GAP_X);
        };
        let things = self.scene.things();
        let taken: Vec<&Thing> = things
            .iter()
            .filter(|t| takes_room(t.kind) && !but.contains(&t.id))
            .collect();
        // A thing fills its cells, unless its words need more.
        let fit = |cells: Cells| {
            let spot = cells.spot(size);
            let (width, height) = (spot.width.max(size.0), spot.height.max(size.1));
            let (cx, cy) = spot.centre();
            Rect::new(
                (cx - width / 2.0).round(),
                (cy - height / 2.0).round(),
                width,
                height,
            )
        };
        // A box of the agent's with a title holds what is put within it.
        let holds = |t: &Thing, spot: Rect| t.mine && t.titled && t.rect.contains(spot);
        // A cell that was asked for is where it is wanted, however near a diagram that is.
        let free = |cells: &Cells| {
            let spot = fit(*cells);
            let clear = |t: &Thing| holds(t, spot) || !t.rect.touches(spot, SHAPE_GAP - 1.0);
            taken.iter().all(|t| clear(t))
        };
        let found = cells.near().find(free);
        let chosen = found.unwrap_or(cells);
        let spot = fit(chosen);
        if chosen != cells {
            self.notes.push(format!(
                "{} is taken, so \"{what}\" went to {}",
                cells.name(),
                chosen.name()
            ));
        } else if found.is_none() {
            self.notes.push(format!(
                "there is no free cell near {} for \"{what}\"",
                cells.name()
            ));
        }
        let asked_room = chosen.spot(size);
        if size.0 > asked_room.width || size.1 > asked_room.height {
            self.notes.push(format!(
                "{} is too small for the words, so \"{what}\" is larger than it",
                chosen.name()
            ));
        }
        self.into = taken
            .iter()
            .filter(|t| holds(t, spot))
            .min_by(|a, b| {
                (a.rect.width * a.rect.height).total_cmp(&(b.rect.width * b.rect.height))
            })
            .map(|t| t.id.clone());
        spot
    }

    /// Makes a container of the agent's larger, if that covers nothing outside it.
    fn grow(&mut self, container: &Thing, to: Rect) -> bool {
        if !container.mine {
            return false;
        }
        let things = self.scene.things();
        let outsider = things.iter().any(|t| {
            t.id != container.id
                && takes_room(t.kind)
                && !container.rect.contains(t.rect)
                && !holds(t, container)
                && t.rect.touches(to, 8.0)
        });
        if outsider || self.scene.item(&container.id).is_none() {
            return false;
        }
        // Whatever holds it has to hold the larger one too.
        if let Some(parent) = holder(&things, container)
            && !parent.rect.contains(to)
            && !self.grow(parent, parent.rect.union(to.grown(spots::EDGE)))
        {
            return false;
        }
        // Growing the parent may have rerouted things, so read this one again.
        let Some(item) = self.scene.item(&container.id) else {
            return false;
        };
        let mut grown = item.mark.clone();
        grown.x = pixel(to.x);
        grown.y = pixel(to.y);
        grown.width = pixel(to.width);
        grown.height = pixel(to.height);
        grown.titled = true;
        let also = self.rerouted(std::slice::from_ref(&grown));
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, grown, also);
        if to != container.rect {
            self.notes
                .push(format!("made \"{}\" bigger to hold it", container.name));
        }
        true
    }

    fn inside(&mut self, size: (f64, f64), container: &Thing, what: &str) -> Rect {
        let things = self.scene.things();
        let held = World {
            kept_off: Vec::new(),
            solid: things
                .iter()
                .filter(|t| {
                    t.id != container.id && takes_room(t.kind) && !t.rect.contains(container.rect)
                })
                .map(|t| t.rect)
                .collect(),
            lines: Vec::new(),
        };
        self.into = Some(container.id.clone());
        // A container's own words move to the top to make room.
        let needs_title = container.mine && !container.titled;
        if let Some(spot) = spots::inside(size, container.rect, &held)
            && (!needs_title || self.grow(container, container.rect))
        {
            return spot;
        }
        let old = container.rect;
        let wide = old.width.max(2.0_f64.mul_add(spots::EDGE, size.0));
        let tall = old.height.max(spots::TITLE + size.1 + spots::EDGE);
        let roomier = [
            Rect::new(old.x, old.y, wide, tall),
            // One more to the right, or one more underneath.
            Rect::new(old.x, old.y, old.width + size.0 + spots::BETWEEN, tall),
            Rect::new(old.x, old.y, wide, old.height + size.1 + spots::BETWEEN),
            Rect::new(
                old.x,
                old.y,
                old.width + size.0 + spots::BETWEEN,
                old.height + size.1 + spots::BETWEEN,
            ),
        ];
        for bigger in roomier {
            if let Some(spot) = spots::inside(size, bigger, &held)
                && self.grow(container, bigger)
            {
                self.into = Some(container.id.clone());
                return spot;
            }
        }
        self.into = None;
        self.notes.push(format!(
            "\"{}\" has no room for \"{what}\", so it went next to it",
            container.name
        ));
        spots::beside(
            size,
            Side::Below,
            container.rect,
            spots::GAP_Y,
            &self.world(&things, &[]),
        )
    }

    fn thing(
        &mut self,
        kind: Kind,
        label: &str,
        name: Option<&str>,
        colour: Colour,
        place: Option<&Place>,
        count: Option<&str>,
    ) {
        if place.is_some_and(|place| place.side == Side::Over) {
            self.missed(label, "only a path can go over something");
            return;
        }
        // Asked for again, drawn or on its way: said quietly, never drawn a second time. Two of
        // a kind are asked for with a name of their own.
        if name.is_none() && self.scene.has_item(label, kind) {
            self.notes.push(format!(
                "\"{label}\" is on the board or on its way already, so it was not drawn again"
            ));
            return;
        }
        let name = self.name(name.unwrap_or(label));
        let (width, height, titled) = self.size(kind, label, &name);
        // Over a range of cells it takes the range's size.
        let range = place
            .filter(|p| p.side == Side::At)
            .and_then(|p| Cells::read(&p.of))
            .filter(|c| c.from != c.to);
        // An arrow with words between the two needs room for them.
        let gap = place.map_or(spots::GAP_X, |place| {
            self.later
                .iter()
                .filter_map(|want| match &want.wanted {
                    Wanted::Link {
                        from, to, label, ..
                    } if [from, to].iter().any(|end| end.eq_ignore_ascii_case(&name))
                        && [from, to]
                            .iter()
                            .any(|end| end.eq_ignore_ascii_case(&place.of)) =>
                    {
                        Some(spots::size(Kind::Text, label).0 + 40.0)
                    }
                    _ => None,
                })
                .fold(spots::GAP_X, f64::max)
        });
        let asked = if range.is_some() {
            spots::size(kind, label)
        } else {
            (width, height)
        };
        // Words beside a diagram are about it, so only an arrow makes them part of it.
        let beside = place.filter(|_| kind != Kind::Text);
        self.of = self.belongs(&[label, &name], beside);
        let spot = self.spot(asked, place, &name, gap);
        let shape = (self.next)();
        self.join(&shape);
        let mut mark = mark(shape.clone(), kind, spot, label, colour);
        mark.titled = titled;
        mark.count = count.map(str::to_owned);
        self.add(mark, name, Vec::new());
        self.scene.put_inside(&shape, self.into.as_deref());
    }

    fn link(
        &mut self,
        kind: Kind,
        from: &str,
        to: &str,
        label: &str,
        (name, colour, via): (Option<&str>, Colour, &[String]),
    ) {
        let called = name.map_or_else(
            || {
                if label.is_empty() {
                    format!("{from} to {to}")
                } else {
                    label.to_owned()
                }
            },
            str::to_owned,
        );
        let (Some(a), Some(b)) = (self.known(from, &called), self.known(to, &called)) else {
            return;
        };
        if a.id == b.id {
            self.missed(&called, "an arrow needs two different things");
            return;
        }
        if a.kind.joins() || b.kind.joins() {
            self.missed(&called, "arrows join shapes and text, not other arrows");
            return;
        }
        let things = self.scene.things();
        let twin = things.iter().any(|t| {
            let ends = [t.ends[0].as_ref(), t.ends[1].as_ref()];
            t.kind.joins() && ends.contains(&Some(&a.id)) && ends.contains(&Some(&b.id))
        });
        // Between two things an arrow in one direction is one arrow, whoever drew it first.
        let again = things.iter().any(|t| {
            t.mine
                && t.kind.joins()
                && t.ends[0].as_ref() == Some(&a.id)
                && t.ends[1].as_ref() == Some(&b.id)
        });
        if again {
            self.notes.push(format!(
                "\"{}\" is already joined to \"{}\" by an arrow, so no second one was drawn",
                a.name, b.name
            ));
            return;
        }
        let mut through = Vec::new();
        for asked in via {
            match Cells::read(asked) {
                Some(cells) => through.push(cells.rect().centre()),
                None => self.notes.push(format!(
                    "\"{asked}\" is not a cell, so the line does not go through it"
                )),
            }
        }
        let solid = blockers(&things, &a, &b);
        let path = if through.is_empty() {
            route::route(end(&a), end(&b), &solid, twin)
        } else {
            route::via(end(&a), end(&b), &through)
        };
        let name = self.name(&called);
        let shape = (self.next)();
        let mut mark = mark(shape, kind, Rect::new(0.0, 0.0, 0.0, 0.0), label, colour);
        mark.from = Some(a.id);
        mark.to = Some(b.id);
        self.add(along(mark, &path), name, Vec::new());
    }

    fn ring(&mut self, around: &[String], name: Option<&str>, colour: Colour) {
        let called = name.map_or_else(
            || format!("ring around {}", around.join(" and ")),
            str::to_owned,
        );
        let mut held = Vec::new();
        for target in around {
            if let Some(thing) = self.known(target, &called) {
                held.push(thing);
            }
        }
        // A ring round an arrow would circle everything between its ends, so the arrow itself
        // is drawn over, stronger.
        let (lines, shapes): (Vec<Thing>, Vec<Thing>) =
            held.into_iter().partition(|t| t.kind.joins());
        let marked = if colour == Colour::Plain {
            Colour::Red
        } else {
            colour
        };
        for line in &lines {
            self.ring_one(&format!("ring around {}", line.name), |shape| {
                let mut new = mark(shape, Kind::Ring, line.rect, "", marked);
                new = along(new, &line.path);
                (new, vec![line.id.clone()])
            });
        }
        let Some(all) = shapes.iter().map(|t| t.rect).reduce(Rect::union) else {
            return;
        };
        let round = spots::ring(all);
        let ids: Vec<String> = shapes.iter().map(|t| t.id.clone()).collect();
        let strangers = shapes.len() > 1
            && self.scene.things().iter().any(|t| {
                takes_room(t.kind)
                    && !t.titled
                    && !ids.contains(&t.id)
                    && round.holds(t.rect.centre())
                    && !t.rect.contains(round)
            });
        if strangers {
            self.notes
                .push("one ring would have taken in other things, so each got its own".to_owned());
            for thing in &shapes {
                self.ring_one(&format!("ring around {}", thing.name), |shape| {
                    let round = spots::ring(thing.rect);
                    (
                        mark(shape, Kind::Ring, round, "", colour),
                        vec![thing.id.clone()],
                    )
                });
            }
            return;
        }
        self.ring_one(&called, |shape| {
            (mark(shape, Kind::Ring, round, "", colour), ids.clone())
        });
    }

    fn ring_one(&mut self, called: &str, make: impl FnOnce(String) -> (Mark, Vec<String>)) {
        let name = self.name(called);
        let shape = (self.next)();
        let (mark, around) = make(shape);
        self.add(mark, name, around);
    }

    fn path(
        &mut self,
        points: &[[u16; 2]],
        size: u16,
        name: Option<&str>,
        colour: Colour,
        place: Option<&Place>,
    ) {
        let mut place = place;
        if let Some(over) = place.filter(|p| p.side == Side::Over)
            && !self
                .scene
                .find(&over.of)
                .is_some_and(|under| under.mine && under.kind == ThingKind::Path)
        {
            self.notes.push(format!(
                "over only goes on a path of yours, so this one went on its own, not on \"{}\"",
                over.of
            ));
            place = None;
        }
        let name = self.name(name.unwrap_or("sketch"));
        let scale = f64::from(size) / 1_000.0;
        let room = (f64::from(size), f64::from(size));
        let spot = self.spot(room, place, &name, spots::GAP_X);
        let path: Vec<Point> = points
            .iter()
            .map(|[x, y]| {
                (
                    f64::from(*x).mul_add(scale, spot.x),
                    f64::from(*y).mul_add(scale, spot.y),
                )
            })
            .collect();
        let shape = (self.next)();
        let mark = mark(shape.clone(), Kind::Path, spot, "", colour);
        self.add(along(mark, &path), name, Vec::new());
        self.scene.put_inside(&shape, self.into.as_deref());
    }

    /// The arrows and rings that have to change when the things in `moved` have their new places.
    fn rerouted(&self, moved: &[Mark]) -> Vec<Mark> {
        let moved: Vec<(String, Rect)> = moved
            .iter()
            .map(|m| (m.shape.clone(), Rect::of(m)))
            .collect();
        self.rerouted_to(&moved)
    }

    /// As `rerouted`, for things of either of them, each with the room it will take.
    fn rerouted_to(&self, moved: &[(String, Rect)]) -> Vec<Mark> {
        let mut things = self.scene.things();
        for (id, rect) in moved {
            if let Some(thing) = things.iter_mut().find(|t| t.id == *id) {
                thing.rect = *rect;
            }
        }
        let ids: Vec<&String> = moved.iter().map(|(id, _)| id).collect();
        let at = |id: &String| things.iter().find(|t| t.id == *id);
        self.scene
            .items()
            .iter()
            .filter(|item| !self.scene.erasing(&item.mark.shape))
            .filter_map(|item| {
                let mark = &item.mark;
                if let (Some(from), Some(to)) = (&mark.from, &mark.to) {
                    if !(ids.contains(&from) || ids.contains(&to)) {
                        return None;
                    }
                    let (a, b) = (at(from)?, at(to)?);
                    return Some(along(mark.clone(), &way_between(&things, a, b, mark)));
                }
                if mark.kind != Kind::Ring || !item.around.iter().any(|id| ids.contains(&id)) {
                    return None;
                }
                // A line drawn over an arrow goes where the arrow goes.
                if !mark.points.is_empty() {
                    let arrow = item.around.first().and_then(at)?;
                    let way = match (&arrow.ends[0], &arrow.ends[1]) {
                        (Some(from), Some(to)) => {
                            let (a, b) = (at(from)?, at(to)?);
                            way_between(&things, a, b, mark)
                        }
                        _ => return None,
                    };
                    return Some(along(mark.clone(), &way));
                }
                let all = item
                    .around
                    .iter()
                    .filter_map(|id| at(id).map(|t| t.rect))
                    .reduce(Rect::union)?;
                let ring = spots::ring(all);
                let mut new = mark.clone();
                new.x = pixel(ring.x);
                new.y = pixel(ring.y);
                new.width = pixel(ring.width);
                new.height = pixel(ring.height);
                Some(new)
            })
            .collect()
    }

    /// The thing to change, or why it can't be. The person's only when they asked for it.
    fn own(&mut self, target: &str, verb: &str) -> Option<Thing> {
        let what = format!("{verb} {target}");
        let Some(thing) = self.resolve(target) else {
            let why = format!("there is nothing called \"{target}\"; look shows the names");
            self.refuse(&what, &why);
            return None;
        };
        if !thing.mine && !self.asked {
            let why = format!(
                "\"{}\" is theirs. Ask them, or, if they just asked you to {verb} it, set \
                 they_asked",
                thing.name
            );
            self.refuse(&what, &why);
            return None;
        }
        // Where they put it is theirs; what is written on it is still yours.
        if self.scene.is_placed(&thing.id) && !self.asked && matches!(verb, "move" | "erase") {
            let why = format!(
                "they put \"{}\" where it is. Ask them, or, if they just asked you to {verb} \
                 it, set they_asked; its words you may still change",
                thing.name
            );
            self.refuse(&what, &why);
            return None;
        }
        Some(thing)
    }

    /// Where a thing goes when it is moved to cells: over several it takes their size, in one
    /// it keeps its own for its words.
    fn cells_for(
        &mut self,
        old: Option<&Mark>,
        thing: &Thing,
        cells: &str,
        but: &[String],
    ) -> Rect {
        let size = (thing.rect.width, thing.rect.height);
        let range = Cells::read(cells).is_some_and(|c| c.from != c.to);
        let natural = match old {
            Some(old) if range && old.kind != Kind::Path => spots::size(old.kind, &old.label),
            // What they drew is made the size of the cells, unless its words need more.
            None if range => spots::size(Kind::Box, thing.text.as_deref().unwrap_or_default()),
            _ => size,
        };
        self.at_cells(natural, cells, &thing.name, but)
    }

    /// What the rest of the sentence is moving elsewhere, which is in nothing's way: each of the
    /// agent's things with a later move that can be made.
    fn leaving(&self, things: &[Thing]) -> Vec<String> {
        self.later
            .iter()
            .filter_map(|want| {
                let Wanted::Move {
                    target,
                    place: Some(place),
                    ..
                } = &want.wanted
                else {
                    return None;
                };
                let thing = self
                    .resolve(target)
                    .filter(|t| t.mine && !t.kind.joins() && t.kind != ThingKind::Ring)?;
                let goes = match place.side {
                    Side::At => Cells::read(&place.of).is_some(),
                    Side::Over => false,
                    side => self.resolve(&place.of).is_some_and(|anchor| {
                        anchor.id != thing.id
                            && !anchor.inside.contains(&thing.id)
                            && (side != Side::Inside || anchor.kind == ThingKind::Box)
                    }),
                };
                goes.then(|| comes_along(things, &thing).1)
            })
            .flatten()
            .collect()
    }

    /// Before a move: what comes along, what is not in its way, and which diagram it joins.
    fn sets_out(
        &mut self,
        things: &[Thing],
        thing: &Thing,
        place: &Place,
    ) -> (Vec<String>, Vec<String>) {
        let (held, mut but) = comes_along(things, thing);
        but.extend(self.leaving(things));
        self.into = None;
        self.of = self
            .belongs(&[], Some(place))
            .or_else(|| self.book.diagrams.iter().position(|d| d.holds(&thing.id)));
        if thing.mine {
            self.join(&thing.id);
        } else {
            let parts = self.scene.unit_of_theirs(&thing.id);
            but.extend(parts.into_iter().map(|p| p.id));
        }
        (held, but)
    }

    fn shift(&mut self, target: &str, place: &Place) {
        let Some(thing) = self.own(target, "move") else {
            return;
        };
        let what = format!("move {target}");
        if thing.kind.joins() || thing.kind == ThingKind::Ring {
            self.missed(
                &what,
                "move works on shapes and text; arrows follow by themselves",
            );
            return;
        }
        let anchor = if place.side == Side::At {
            Some(thing.clone())
        } else {
            self.resolve(&place.of)
        };
        let Some(anchor) = anchor else {
            let why = format!("there is nothing called \"{}\"", place.of);
            self.refuse(&what, &why);
            return;
        };
        if anchor.id == thing.id && place.side != Side::At {
            self.refuse(&what, "a thing can't be moved next to itself");
            return;
        }
        let old = self.scene.item(&thing.id).map(|item| item.mark.clone());
        let things = self.scene.things();
        if anchor.inside.contains(&thing.id) && place.side != Side::At {
            self.refuse(&what, "a thing can't be moved next to what it holds");
            return;
        }
        let (held, but) = self.sets_out(&things, &thing, place);
        let size = (thing.rect.width, thing.rect.height);
        let spot = match place.side {
            Side::At => self.cells_for(old.as_ref(), &thing, &place.of, &but),
            Side::Inside if anchor.kind == ThingKind::Box => {
                self.inside(size, &anchor, &thing.name)
            }
            Side::Inside => {
                self.refuse(&what, "only a box can hold things");
                return;
            }
            Side::Over => {
                self.refuse(&what, "only a path can go over something");
                return;
            }
            way => {
                // Beside something in a container is in it too, if there is room there.
                let world = self.world(&things, &but);
                let mut spot = spots::beside(size, way, anchor.rect, spots::GAP_X, &world);
                // Two lists side by side stand as columns, their tops level.
                let columns = matches!(way, Side::RightOf | Side::LeftOf)
                    && !thing.rows.is_empty()
                    && !anchor.rows.is_empty();
                let level = Rect::new(spot.x, anchor.rect.y, size.0, size.1);
                if columns && world.free(level) {
                    spot = level;
                }
                self.into = holder(&things, &anchor)
                    .filter(|h| h.id != thing.id && h.rect.contains(spot))
                    .map(|h| h.id.clone());
                spot
            }
        };
        let Some(old) = old else {
            self.put_theirs(&thing, spot, &what);
            return;
        };
        self.notes.extend(left_behind(&things, &thing));
        let (dx, dy) = (pixel(spot.x - thing.rect.x), pixel(spot.y - thing.rect.y));
        let slid = |mark: &Mark| mark.shifted(dx, dy);
        let mut new = slid(&old);
        if place.side == Side::At && old.points.is_empty() {
            new.x = pixel(spot.x);
            new.y = pixel(spot.y);
            new.width = pixel(spot.width);
            new.height = pixel(spot.height);
        }
        let mut moved = vec![new.clone()];
        moved.extend(
            self.scene
                .items()
                .iter()
                .filter(|item| held.contains(&item.mark.shape) && !item.mark.kind.joins())
                .map(|item| slid(&item.mark)),
        );
        let mut also = self.rerouted(&moved);
        also.splice(0..0, moved.into_iter().skip(1));
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, new.clone(), also);
        self.scene.put_inside(&thing.id, self.into.as_deref());
        self.book.moved_to(&thing.id, &new);
    }

    fn wipe(&mut self, target: &str) {
        let Some(thing) = self.own(target, "erase") else {
            return;
        };
        if !thing.mine {
            self.wipe_theirs(&thing);
            return;
        }
        let mut targets = vec![thing.id.clone()];
        let mut with = Vec::new();
        for item in self.scene.items() {
            let mark = &item.mark;
            if self.scene.erasing(&mark.shape) {
                continue;
            }
            let tied = mark.from.as_ref() == Some(&thing.id) || mark.to.as_ref() == Some(&thing.id);
            // A ring round nothing else goes too, and so does a message to or from it.
            let ringed = !item.around.is_empty()
                && if mark.kind.joins() {
                    item.around.contains(&thing.id)
                } else {
                    item.around.iter().all(|id| *id == thing.id)
                };
            if tied || ringed {
                targets.push(mark.shape.clone());
                with.push(format!("\"{}\"", item.name));
            }
        }
        if !with.is_empty() {
            self.notes.push(format!(
                "erasing \"{}\" also takes {}",
                thing.name,
                with.join(", ")
            ));
        }
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.erase(id, self.sentence, targets);
    }

    /// A heading with its lines, as one thing. Beside another list it takes the same width and
    /// starts at the same height, so that they stand as columns.
    fn list(
        &mut self,
        heading: &str,
        lines: &[String],
        (name, colour, place): (Option<&str>, Colour, Option<&Place>),
    ) {
        let rows: Vec<String> = lines
            .iter()
            .map(|l| wrap_row(&format!("{BULLET}{l}"), WIDEST_LIST))
            .collect();
        let name = self.name(name.unwrap_or(heading));
        let (mut width, height) = list_size(heading, &rows);
        let beside = place
            .filter(|p| matches!(p.side, Side::RightOf | Side::LeftOf))
            .and_then(|p| self.resolve(&p.of))
            .filter(|thing| !thing.rows.is_empty());
        if let Some(other) = &beside {
            width = width.max(other.rect.width);
        }
        // A list beside a part of a diagram is about it, so it stands in the diagram's room.
        self.of = self.belongs(&[heading, &name], place);
        let mut spot = self.spot((width, height), place, &name, layout_gap());
        if let Some(other) = &beside {
            let level = Rect::new(spot.x, other.rect.y, width, height);
            let things = self.scene.things();
            if self.world(&things, &[]).free(level) {
                spot = level;
            }
        }
        let shape = (self.next)();
        self.join(&shape);
        let mut mark = mark(shape.clone(), Kind::Box, spot, heading, colour);
        mark.titled = true;
        mark.rows = rows;
        self.add(mark, name, Vec::new());
        self.scene.put_inside(&shape, self.into.as_deref());
    }

    fn line_of(&mut self, target: &str, edit: &Edit) {
        let what = format!("change {target}");
        let Some(thing) = self.own(target, "change") else {
            return;
        };
        if let Edit::Reword { to, .. } = edit
            && !thing.mine
        {
            self.reword_theirs(&thing, to);
            return;
        }
        let Some(mut new) = self.scene.item(&thing.id).map(|item| item.mark.clone()) else {
            return;
        };
        if new.rows.is_empty() && !new.titled {
            self.refuse(&what, "only a list has lines");
            return;
        }
        let wide = WIDEST_LIST.max(f64::from(new.width));
        let line_on = |line: &str| wrap_row(&format!("{BULLET}{line}"), wide);
        let words = |row: &str| {
            unwrap_row(row)
                .trim_start_matches(STRUCK)
                .trim_start_matches(BULLET)
                .to_lowercase()
        };
        let found = |rows: &[String], wanted: &str| {
            let wanted = wanted.to_lowercase();
            rows.iter()
                .position(|r| words(r) == wanted)
                .or_else(|| rows.iter().position(|r| words(r).contains(&wanted)))
        };
        match edit {
            Edit::Add(line) if new.rows.len() < 16 => new.rows.push(line_on(line)),
            Edit::Add(_) => {
                self.refuse(&what, "the list is full; start another beside it");
                return;
            }
            Edit::Strike(line) | Edit::Reword { from: line, .. } => {
                let Some(row) = found(&new.rows, line).and_then(|at| new.rows.get_mut(at)) else {
                    self.refuse(&what, &format!("it has no line \"{line}\""));
                    return;
                };
                *row = match edit {
                    Edit::Reword { to, .. } => line_on(to),
                    _ => format!("{STRUCK}{}", row.trim_start_matches(STRUCK)),
                };
            }
        }
        self.resize(&thing, new);
    }

    fn recolour(&mut self, target: &str, colour: Colour) {
        let Some(thing) = self.own(target, "colour") else {
            return;
        };
        if !thing.mine {
            self.recolour_theirs(&thing, colour);
            return;
        }
        let Some(mut new) = self.scene.item(&thing.id).map(|item| item.mark.clone()) else {
            return;
        };
        new.colour = colour;
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene
            .change(id, self.sentence, new.clone(), Vec::new());
        self.book.moved_to(&thing.id, &new);
    }

    /// Other words on a shape or a text.
    fn reword(&mut self, target: &str, to: &str) {
        let Some(thing) = self.own(target, "reword") else {
            return;
        };
        if !thing.mine {
            self.reword_theirs(&thing, to);
            return;
        }
        let Some(mut new) = self.scene.item(&thing.id).map(|item| item.mark.clone()) else {
            return;
        };
        to.clone_into(&mut new.label);
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene
            .change(id, self.sentence, new.clone(), Vec::new());
        self.book.moved_to(&thing.id, &new);
    }

    /// Changes how many a thing stands for, and nothing else about it.
    fn count(&mut self, target: &str, count: &str) {
        let what = format!("count {target}");
        let Some(thing) = self.own(target, "change") else {
            return;
        };
        let Some(mut new) = self.scene.item(&thing.id).map(|item| item.mark.clone()) else {
            return;
        };
        if thing.kind.joins() {
            self.refuse(&what, "only a shape can stand for many");
            return;
        }
        new.count = Some(count.to_owned());
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene
            .change(id, self.sentence, new.clone(), Vec::new());
        self.book.moved_to(&thing.id, &new);
    }

    fn want(&mut self, wanted: &Wanted) {
        match wanted {
            Wanted::Thing {
                kind,
                label,
                name,
                colour,
                place,
                count,
            } => self.thing(
                *kind,
                label,
                name.as_deref(),
                *colour,
                place.as_ref(),
                count.as_deref(),
            ),
            Wanted::Count { target, count } => self.count(target, count),
            Wanted::Recolour { target, colour } => self.recolour(target, *colour),
            Wanted::Reword { target, to } => self.reword(target, to),
            Wanted::Tidy { targets } => self.tidy(targets),
            Wanted::List {
                heading,
                lines,
                name,
                colour,
                place,
            } => self.list(heading, lines, (name.as_deref(), *colour, place.as_ref())),
            Wanted::Line { target, edit } => self.line_of(target, edit),
            Wanted::Link {
                kind,
                from,
                to,
                label,
                name,
                colour,
                via,
            } => self.link(*kind, from, to, label, (name.as_deref(), *colour, via)),
            Wanted::Ring {
                around,
                name,
                colour,
            } => self.ring(around, name.as_deref(), *colour),
            Wanted::Path {
                points,
                size,
                name,
                colour,
                place,
            } => self.path(points, *size, name.as_deref(), *colour, place.as_ref()),
            Wanted::Move {
                target,
                place: Some(place),
                ..
            } => self.shift(target, place),
            Wanted::Move {
                target,
                place: None,
                diagram,
            } => self.settle(target, diagram.as_deref()),
            Wanted::Erase { target } => self.wipe(target),
            Wanted::Show { target, diagram } => self.show(target, diagram.as_deref()),
        }
    }
}

/// The words a sentence is likely to name a new thing with.
pub(crate) fn naming(wanted: &Wanted) -> Option<String> {
    match wanted {
        Wanted::Thing { label, .. } => Some(label.clone()),
        Wanted::Link { label, to, .. } => Some(if label.is_empty() { to } else { label }.clone()),
        Wanted::Ring { around, .. } => around.first().cloned(),
        Wanted::Move { target, .. }
        | Wanted::Line { target, .. }
        | Wanted::Count { target, .. }
        | Wanted::Recolour { target, .. }
        | Wanted::Reword { target, .. }
        | Wanted::Erase { target }
        | Wanted::Show { target, .. } => Some(target.clone()),
        Wanted::Tidy { targets } => targets.first().cloned(),
        Wanted::Path { name, .. } => name.clone(),
        Wanted::List { heading, .. } => Some(heading.clone()),
    }
}

/// Checks the plan before the pen moves, and puts right what it can among the new things: an
/// arrow that ran into something drawn after it, a shape that landed on another.
fn mend(scene: &mut Scene, planned: &[Planned], notes: &mut Vec<String>) {
    let new = |id: &String| {
        planned.iter().any(|p| p.shape == *id)
            && matches!(scene.act(id), Some(Act::Draw(_)))
            // A diagram's parts are where its plan has them.
            && scene.item(id).is_some_and(|item| item.diagram.is_none())
    };
    let faults = check(&scene.things(), None, &[]);
    let mut moves = Vec::new();
    let mut reroutes = Vec::new();
    for fault in faults {
        match (fault.problem.rule, fault.ids.as_slice()) {
            ("overlap", [top, under]) if new(top) => moves.push((top.clone(), under.clone())),
            ("through", [arrow, _]) if new(arrow) => reroutes.push(arrow.clone()),
            _ => {}
        }
    }
    for (top, under) in moves {
        let things = scene.things();
        let (Some(item), Some(under)) = (
            scene.item(&top),
            things.iter().find(|t| t.id == under).cloned(),
        ) else {
            continue;
        };
        let mut mark = item.mark.clone();
        if mark.kind.joins() || mark.kind == Kind::Path {
            continue;
        }
        let at = Rect::of(&mark);
        let spot = spots::beside(
            (at.width, at.height),
            Side::Below,
            under.rect,
            spots::GAP_X,
            &world(&things, std::slice::from_ref(&top)),
        );
        mark.x = pixel(spot.x);
        mark.y = pixel(spot.y);
        notes.push(format!(
            "moved \"{}\" under \"{}\" to keep them apart",
            item.name, under.name
        ));
        reroutes.extend(
            scene
                .items()
                .iter()
                .filter(|i| [&i.mark.from, &i.mark.to].contains(&&Some(top.clone())))
                .map(|i| i.mark.shape.clone()),
        );
        scene.replan(mark);
    }
    for arrow in reroutes {
        let things = scene.things();
        let Some(item) = scene.item(&arrow) else {
            continue;
        };
        let at = |id: &Option<String>| things.iter().find(|t| Some(&t.id) == id.as_ref());
        if let (Some(a), Some(b)) = (at(&item.mark.from), at(&item.mark.to)) {
            let path = route::route(end(a), end(b), &blockers(&things, a, b), false);
            scene.replan(along(item.mark.clone(), &path));
        }
    }
}

/// Works out each thing wanted of a sentence and puts it on the board, in order. The notes say
/// what could not be done as asked.
pub(crate) fn place(
    scene: &mut Scene,
    book: &mut Book,
    sentence: u64,
    text: &str,
    wants: &[Want],
    mut next_shape: impl FnMut() -> String,
) -> (Vec<Planned>, Vec<String>) {
    let words: Vec<String> = text
        .split_whitespace()
        .map(bare)
        .filter(|w| !w.is_empty())
        .collect();
    let mut planned = Vec::new();
    let mut notes = Vec::new();
    let mut drawn = 0;
    for (at, want) in wants.iter().enumerate() {
        let mut plan = Plan {
            scene,
            book,
            drawn,
            silent: words.is_empty(),
            sentence,
            notes: Vec::new(),
            made: Vec::new(),
            next: &mut next_shape,
            later: wants.get(at.saturating_add(1)..).unwrap_or_default(),
            into: None,
            of: None,
            asked: want.they_asked,
        };
        plan.want(&want.wanted);
        // A part of a plan counts what it shows; anything else is one thing. The tool already
        // holds a sentence to three wants.
        if !matches!(want.wanted, Wanted::Show { .. }) {
            plan.drawn = plan.drawn.saturating_add(1);
        }
        drawn = plan.drawn;
        notes.append(&mut plan.notes);
        let made = plan.made;
        // Without a word of the agent's choosing, the one that names it.
        let named = want
            .on_word
            .clone()
            .or_else(|| naming(&want.wanted).filter(|name| find(&words, name).is_some()));
        let word = named.as_deref().and_then(|wanted| {
            let found = find(&words, wanted);
            if found.is_none() {
                notes.push(format!(
                    "\"{wanted}\" is not in the sentence, so its drawing starts at once"
                ));
            }
            found
        });
        planned.extend(made.into_iter().map(|shape| Planned {
            shape,
            word,
            on_word: named.clone(),
        }));
    }
    mend(scene, &planned, &mut notes);
    // A new line across another is said at once, before they have to ask.
    let new: Vec<String> = planned.iter().map(|p| p.shape.clone()).collect();
    if !new.is_empty() {
        notes.extend(
            crate::scene::crossings(&scene.things(), &new)
                .into_iter()
                .take(3)
                .map(|(a, b)| format!("\"{a}\" crosses \"{b}\"; tidy that up by moving one end")),
        );
    }
    (planned, notes)
}

/// The start of the planned word in the voice's own word times.
fn start_of(planned: &Planned, words: &[Word]) -> u64 {
    let Some(at) = planned.word else { return 0 };
    let spoken: Vec<String> = words.iter().map(|word| bare(&word.text)).collect();
    // The voice may cut words differently from the text; then count.
    let at = planned
        .on_word
        .as_deref()
        .and_then(|wanted| find(&spoken, wanted))
        .unwrap_or(at);
    words.get(at).map_or(0, |word| word.start_ms)
}

/// How long the pen takes over one stroke.
fn takes(act: &Act) -> u64 {
    let typing = |label: &str| {
        let letters = u64::try_from(label.chars().count()).unwrap_or(0);
        letters.saturating_mul(35).min(500)
    };
    // What is drawn along with a thing takes the pen a little longer.
    let along = |mark: &Mark| {
        u64::try_from(mark.with.len())
            .unwrap_or(0)
            .saturating_mul(80)
            .min(320)
    };
    match act {
        Act::Draw(mark) => along(mark).saturating_add(match mark.kind {
            Kind::Box | Kind::Circle | Kind::Diamond => typing(&mark.label).saturating_add(450),
            Kind::Text => typing(&mark.label).saturating_add(150),
            Kind::Arrow | Kind::Line => typing(&mark.label).saturating_add(350),
            Kind::Ring => 550,
            Kind::Path => 800,
        }),
        // Slow enough to follow with the eye.
        Act::Move { .. } | Act::Adjust { .. } => 900,
        Act::Erase { .. } => 350,
    }
}

/// The strokes of a sentence, now that the voice has said when each word comes. One after another,
/// as a hand does. A thing the person has taken over in the meantime is left out.
pub(crate) fn strokes(scene: &Scene, planned: &[Planned], words: &[Word]) -> Vec<Stroke> {
    let mut free = 0_u64;
    // What the person put where it is says so, so that the page goes on drawing on it.
    let placed = |mark: &Mark| Mark {
        placed: scene.is_placed(&mark.shape),
        ..mark.clone()
    };
    let placed_all = |marks: &[Mark]| marks.iter().map(placed).collect::<Vec<_>>();
    planned
        .iter()
        .filter_map(|plan| {
            let act = scene.act(&plan.shape)?;
            let start_ms = start_of(plan, words).max(free);
            let end_ms = start_ms.saturating_add(takes(act));
            free = end_ms;
            Some(match act {
                Act::Draw(mark) => Stroke::Draw {
                    mark: placed(mark),
                    start_ms,
                    end_ms,
                },
                Act::Move { mark, also } => Stroke::Move {
                    shape: plan.shape.clone(),
                    mark: placed(mark),
                    also: placed_all(also),
                    start_ms,
                    end_ms,
                },
                Act::Adjust { changes, also, .. } => Stroke::Adjust {
                    shape: plan.shape.clone(),
                    changes: changes.clone(),
                    also: placed_all(also),
                    start_ms,
                    end_ms,
                },
                Act::Erase { targets } => Stroke::Erase {
                    shape: plan.shape.clone(),
                    targets: targets.clone(),
                    start_ms,
                    end_ms,
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod eval_checking;
#[cfg(test)]
mod eval_diagrams;
#[cfg(test)]
mod eval_drawing;
#[cfg(test)]
mod tests;
