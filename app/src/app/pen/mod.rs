//! Turns "a box called Queue, right of API" into strokes with places and times.
//!
//! This file knows what belongs together: names, who is inside whom, what joins what. Where things
//! go is `spots` for one thing and `app::layout` for a diagram, which also knows the way arrows take.

use crate::domain::page::{Colour, Kind, Mark, Stroke, Word};
use crate::domain::talk::{Place, Side, Want, Wanted};
use crate::scene::{Act, Item, Point, Rect, Scene, Thing, ThingKind, check, pixel};

use crate::app::layout::Book;
use crate::app::layout::route::{self, End};
use spots::World;

mod show;
mod spots;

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
    sentence: u64,
    notes: Vec<String>,
    /// The strokes asked for by the want at hand.
    made: Vec<String>,
    next: N,
    /// The words of this sentence's later wants, for sizing what they go into.
    later: &'a [Want],
    /// What the thing being placed is being put inside.
    into: Option<String>,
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
        self.notes.push(format!("\"{what}\" was not drawn: {why}"));
    }

    /// A change that can't be made. Nothing is missing from the board for it, so it is only said.
    fn refuse(&mut self, what: &str, why: &str) {
        self.notes.push(format!("\"{what}\" was not done: {why}"));
    }

    /// What a name means: a part of a diagram first, the one being talked about before the
    /// others, then anything on the board.
    fn resolve(&self, name: &str) -> Option<Thing> {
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

    /// Where a new shape of this size goes, growing what it goes into if need be.
    fn spot(&mut self, size: (f64, f64), place: Option<&Place>, what: &str, gap: f64) -> Rect {
        self.into = None;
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
            return spots::after(size, last, &world(&things, &[]));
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
                spots::beside(size, Side::Below, anchor.rect, gap, &world(&things, &[]))
            }
            Side::Over => anchor.rect,
            _ => {
                // Next to something that is in a container means inside it as well.
                let holder = holder(&things, &anchor).cloned();
                let but: Vec<String> = holder.iter().map(|h| h.id.clone()).collect();
                let spot = spots::beside(size, way, anchor.rect, gap, &world(&things, &but));
                if spot != spots::beside(size, way, anchor.rect, gap, &World::default()) {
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
            &world(&things, &[]),
        )
    }

    fn thing(
        &mut self,
        kind: Kind,
        label: &str,
        name: Option<&str>,
        colour: Colour,
        place: Option<&Place>,
    ) {
        if place.is_some_and(|place| place.side == Side::Over) {
            self.missed(label, "only a path can go over something");
            return;
        }
        let name = self.name(name.unwrap_or(label));
        let (width, height, titled) = self.size(kind, label, &name);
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
        let spot = self.spot((width, height), place, &name, gap);
        let shape = (self.next)();
        let mut mark = mark(shape.clone(), kind, spot, label, colour);
        mark.titled = titled;
        self.add(mark, name, Vec::new());
        self.scene.put_inside(&shape, self.into.as_deref());
    }

    fn link(
        &mut self,
        kind: Kind,
        from: &str,
        to: &str,
        label: &str,
        name: Option<&str>,
        colour: Colour,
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
        let path = route::route(end(&a), end(&b), &blockers(&things, &a, &b), twin);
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
        let Some(all) = held.iter().map(|t| t.rect).reduce(Rect::union) else {
            return;
        };
        let name = self.name(&called);
        let shape = (self.next)();
        let mark = mark(shape, Kind::Ring, spots::ring(all), "", colour);
        self.add(mark, name, held.into_iter().map(|t| t.id).collect());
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
        let mut things = self.scene.things();
        for mark in moved {
            if let Some(thing) = things.iter_mut().find(|t| t.id == mark.shape) {
                thing.rect = Rect::of(mark);
            }
        }
        let ids: Vec<&String> = moved.iter().map(|m| &m.shape).collect();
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
                    let path = route::route(end(a), end(b), &blockers(&things, a, b), false);
                    return Some(along(mark.clone(), &path));
                }
                if mark.kind != Kind::Ring || !item.around.iter().any(|id| ids.contains(&id)) {
                    return None;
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

    /// The thing of the agent's to move or erase, or why it can't be.
    fn own(&mut self, target: &str, verb: &str) -> Option<Thing> {
        let what = format!("{verb} {target}");
        let Some(thing) = self.resolve(target) else {
            let why = format!("there is nothing called \"{target}\"; look shows the names");
            self.refuse(&what, &why);
            return None;
        };
        if !thing.mine {
            let why = format!(
                "\"{}\" is the person's, so ask them to {verb} it",
                thing.name
            );
            self.refuse(&what, &why);
            return None;
        }
        Some(thing)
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
        let Some(anchor) = self.resolve(&place.of) else {
            let why = format!("there is nothing called \"{}\"", place.of);
            self.refuse(&what, &why);
            return;
        };
        if anchor.id == thing.id {
            self.refuse(&what, "a thing can't be moved next to itself");
            return;
        }
        let Some(old) = self.scene.item(&thing.id).map(|item| item.mark.clone()) else {
            return;
        };
        let things = self.scene.things();
        if anchor.inside.contains(&thing.id) {
            self.refuse(&what, "a thing can't be moved next to what it holds");
            return;
        }
        // What is inside it comes along.
        let held: Vec<String> = things
            .iter()
            .filter(|t| t.inside.contains(&thing.id))
            .map(|t| t.id.clone())
            .collect();
        let mut but = held.clone();
        but.push(thing.id.clone());
        // Arrows on what moves are routed afresh, so they don't count as in the way.
        but.extend(
            things
                .iter()
                .filter(|t| {
                    t.ends
                        .iter()
                        .flatten()
                        .any(|end| *end == thing.id || held.contains(end))
                })
                .map(|t| t.id.clone()),
        );
        let size = (thing.rect.width, thing.rect.height);
        self.into = None;
        let spot = match place.side {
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
                let spot =
                    spots::beside(size, way, anchor.rect, spots::GAP_X, &world(&things, &but));
                self.into = holder(&things, &anchor)
                    .filter(|h| h.id != thing.id && h.rect.contains(spot))
                    .map(|h| h.id.clone());
                spot
            }
        };
        self.notes.extend(left_behind(&things, &thing));
        let (dx, dy) = (pixel(spot.x - thing.rect.x), pixel(spot.y - thing.rect.y));
        let slid = |mark: &Mark| mark.shifted(dx, dy);
        let new = slid(&old);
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

    fn want(&mut self, wanted: &Wanted) {
        match wanted {
            Wanted::Thing {
                kind,
                label,
                name,
                colour,
                place,
            } => self.thing(*kind, label, name.as_deref(), *colour, place.as_ref()),
            Wanted::Link {
                kind,
                from,
                to,
                label,
                name,
                colour,
            } => self.link(*kind, from, to, label, name.as_deref(), *colour),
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
fn naming(wanted: &Wanted) -> Option<String> {
    match wanted {
        Wanted::Thing { label, .. } => Some(label.clone()),
        Wanted::Link { label, to, .. } => Some(if label.is_empty() { to } else { label }.clone()),
        Wanted::Ring { around, .. } => around.first().cloned(),
        Wanted::Move { target, .. } | Wanted::Erase { target } | Wanted::Show { target, .. } => {
            Some(target.clone())
        }
        Wanted::Path { name, .. } => name.clone(),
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
            sentence,
            notes: Vec::new(),
            made: Vec::new(),
            next: &mut next_shape,
            later: wants.get(at.saturating_add(1)..).unwrap_or_default(),
            into: None,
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
        Act::Move { .. } => 900,
        Act::Erase { .. } => 350,
    }
}

/// The strokes of a sentence, now that the voice has said when each word comes. One after another,
/// as a hand does. A thing the person has taken over in the meantime is left out.
pub(crate) fn strokes(scene: &Scene, planned: &[Planned], words: &[Word]) -> Vec<Stroke> {
    let mut free = 0_u64;
    planned
        .iter()
        .filter_map(|plan| {
            let act = scene.act(&plan.shape)?;
            let start_ms = start_of(plan, words).max(free);
            let end_ms = start_ms.saturating_add(takes(act));
            free = end_ms;
            Some(match act {
                Act::Draw(mark) => Stroke::Draw {
                    mark: mark.clone(),
                    start_ms,
                    end_ms,
                },
                Act::Move { mark, also } => Stroke::Move {
                    shape: plan.shape.clone(),
                    mark: mark.clone(),
                    also: also.clone(),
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
