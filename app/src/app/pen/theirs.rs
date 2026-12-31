//! What is done to the person's things, which they asked for: moved, coloured, worded, wiped and
//! tidied. All that one sentence asks goes in one stroke, so that it is one step to undo.

use crate::domain::page::{Change, Colour, Mark};
use crate::scene::{Rect, Shaped, Thing, ThingKind, pixel};

use super::{Plan, SHAPE_GAP, spots};
use crate::app::layout::room_for_words;

/// How near the end of a loose arrow has to be to a thing to be tied to it.
const TIED_WITHIN: f64 = 24.0;

/// How wide a letter on an arrow is on the page, and how tall a line of them.
const LETTER: f64 = 11.0;
const LINE: f64 = 25.0;

/// One thing being tidied: what moves as one, and the room it takes now.
struct Unit {
    thing: Thing,
    parts: Vec<Shaped>,
    at: Rect,
}

/// Which row or column each of these middles is in: a new one starts where the next middle is
/// more than `apart` from the one before it, so a ragged row is still one row.
fn lanes(middles: &[f64], apart: f64) -> Vec<usize> {
    let mut sorted: Vec<usize> = (0..middles.len()).collect();
    let middle = |i: usize| middles.get(i).copied().unwrap_or_default();
    sorted.sort_by(|a, b| middle(*a).total_cmp(&middle(*b)));
    let mut of = vec![0; middles.len()];
    let (mut lane, mut last) = (0_usize, sorted.first().map_or(0.0, |i| middle(*i)));
    for i in sorted {
        if middle(i) - last > apart {
            lane = lane.saturating_add(1);
        }
        last = middle(i);
        if let Some(slot) = of.get_mut(i) {
            *slot = lane;
        }
    }
    of
}

/// Where each lane starts and how wide it is, when the widest thing in it sets its width.
fn tracks(of: &[usize], sizes: &[f64], from: f64, gap: f64) -> Vec<(f64, f64)> {
    let count = of.iter().max().map_or(0, |last| last.saturating_add(1));
    let mut at = from;
    (0..count)
        .map(|lane| {
            let widest = of
                .iter()
                .zip(sizes)
                .filter(|(l, _)| **l == lane)
                .map(|(_, size)| *size)
                .fold(0.0, f64::max);
            let track = (at, widest);
            at += widest + gap;
            track
        })
        .collect()
}

/// Lines up and spaces things of these sizes, keeping their order and rough places.
fn lined_up(rooms: &[Rect], (gap_x, gap_y): (f64, f64)) -> Vec<Rect> {
    let middles_x: Vec<f64> = rooms.iter().map(|r| r.centre().0).collect();
    let middles_y: Vec<f64> = rooms.iter().map(|r| r.centre().1).collect();
    let widths: Vec<f64> = rooms.iter().map(|r| r.width).collect();
    let heights: Vec<f64> = rooms.iter().map(|r| r.height).collect();
    // Middles this near, as a part of the usual size, are meant to be in line.
    let near = |sizes: &[f64]| {
        let count = f64::from(u32::try_from(sizes.len()).unwrap_or(u32::MAX));
        sizes.iter().sum::<f64>() / count.max(1.0) * 0.75
    };
    let rows = lanes(&middles_y, near(&heights));
    let mut columns = lanes(&middles_x, near(&widths));
    let shared = |columns: &[usize]| {
        let mut taken: Vec<(usize, usize)> =
            rows.iter().copied().zip(columns.iter().copied()).collect();
        taken.sort_unstable();
        let before = taken.len();
        taken.dedup();
        taken.len() < before
    };
    // Two that would land in one place: then each row is just read left to right.
    if shared(&columns) {
        columns = (0..rooms.len())
            .map(|i| {
                (0..rooms.len())
                    .filter(|o| rows.get(*o) == rows.get(i))
                    .filter(|o| middles_x.get(*o) < middles_x.get(i))
                    .count()
            })
            .collect();
    }
    let left = rooms.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let top = rooms.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let across = tracks(&columns, &widths, left, gap_x);
    let down = tracks(&rows, &heights, top, gap_y);
    rooms
        .iter()
        .zip(columns.iter().zip(&rows))
        .map(|(room, (column, row))| {
            let (x, width) = across.get(*column).copied().unwrap_or((room.x, room.width));
            let (y, height) = down.get(*row).copied().unwrap_or((room.y, room.height));
            Rect::new(
                (x + (width - room.width) / 2.0).round(),
                (y + (height - room.height) / 2.0).round(),
                room.width,
                room.height,
            )
        })
        .collect()
}

impl<N: FnMut() -> String> Plan<'_, N> {
    /// Puts changes in the sentence's one stroke on the person's things.
    fn adjust(&mut self, changes: Vec<Change>, also: Vec<Mark>, name: &str) {
        let id = (self.next)();
        if self
            .scene
            .adjust(id.clone(), self.sentence, (changes, also), name)
        {
            self.made.push(id);
        }
    }

    /// The shapes of one of the person's things, unless any of them is locked.
    fn parts(&mut self, thing: &Thing, what: &str) -> Option<Vec<Shaped>> {
        let parts = self.scene.unit_of_theirs(&thing.id);
        if parts.iter().any(|part| self.scene.locked(&part.id)) {
            self.refuse(what, &format!("\"{}\" is locked", thing.name));
            return None;
        }
        (!parts.is_empty()).then_some(parts)
    }

    /// Takes one of the person's things to `spot`, and the arrows on it after it.
    pub(super) fn put_theirs(&mut self, thing: &Thing, spot: Rect, what: &str) {
        let Some(parts) = self.parts(thing, what) else {
            return;
        };
        let Some(old) = self.scene.room_of_theirs(&parts) else {
            return;
        };
        let (dx, dy) = (spot.x - old.x, spot.y - old.y);
        // A new size is for a thing of one shape; a group only moves.
        let resized = parts.len() == 1
            && (pixel(spot.width), pixel(spot.height)) != (pixel(old.width), pixel(old.height))
            && matches!(
                thing.kind,
                ThingKind::Box | ThingKind::Circle | ThingKind::Diamond
            );
        let changes = parts
            .iter()
            .map(|part| Change {
                id: part.id.clone(),
                at: Some([pixel(part.x + dx), pixel(part.y + dy)]),
                size: resized.then(|| [pixel(spot.width), pixel(spot.height)]),
                ..Change::default()
            })
            .collect();
        let moved = [(thing.id.clone(), spot)];
        let also = self.rerouted_to(&moved);
        self.adjust(changes, also, &thing.name);
        self.notes.push(format!("moved their \"{}\"", thing.name));
    }

    pub(super) fn recolour_theirs(&mut self, thing: &Thing, colour: Colour) {
        let what = format!("colour {}", thing.name);
        let Some(parts) = self.parts(thing, &what) else {
            return;
        };
        let changes = parts
            .iter()
            .map(|part| Change {
                id: part.id.clone(),
                colour: Some(colour),
                ..Change::default()
            })
            .collect();
        self.adjust(changes, Vec::new(), &thing.name);
        self.notes
            .push(format!("coloured their \"{}\"", thing.name));
    }

    pub(super) fn reword_theirs(&mut self, thing: &Thing, to: &str) {
        let what = format!("reword {}", thing.name);
        if thing.text.is_none() {
            self.refuse(&what, "it has no words to change");
            return;
        }
        if self.parts(thing, &what).is_none() {
            return;
        }
        let change = Change {
            id: thing.id.clone(),
            text: Some(to.to_owned()),
            ..Change::default()
        };
        self.adjust(vec![change], Vec::new(), &thing.name);
        self.notes
            .push(format!("reworded their \"{}\"", thing.name));
    }

    pub(super) fn wipe_theirs(&mut self, thing: &Thing) {
        let what = format!("erase {}", thing.name);
        let Some(parts) = self.parts(thing, &what) else {
            return;
        };
        let changes = parts
            .iter()
            .map(|part| Change {
                id: part.id.clone(),
                erase: true,
                ..Change::default()
            })
            .collect();
        self.adjust(changes, Vec::new(), &thing.name);
        self.notes.push(format!("erased their \"{}\"", thing.name));
    }

    /// The things these names stand for: each one, or what is inside a ring when one is named.
    fn named(&mut self, targets: &[String]) -> Option<Vec<Thing>> {
        let mut found = Vec::new();
        for target in targets {
            found.push(self.known(target, "tidy")?);
        }
        let things = self.scene.things();
        if let [ring] = found.as_slice()
            && (ring.kind == ThingKind::Ring || ring.hollow)
        {
            let held: Vec<Thing> = things
                .iter()
                .filter(|t| t.id != ring.id && !t.kind.joins() && ring.rect.contains(t.rect))
                .cloned()
                .collect();
            if held.len() > 1 {
                return Some(held);
            }
        }
        found.retain(|t| !t.kind.joins());
        Some(found)
    }

    /// Each thing once, with what moves with it; what is locked is left out.
    fn units(&mut self, things: Vec<Thing>) -> Vec<Unit> {
        let mut units: Vec<Unit> = Vec::new();
        for thing in things {
            let part_of = |unit: &Unit| {
                unit.thing.id == thing.id || unit.parts.iter().any(|p| p.id == thing.id)
            };
            if units.iter().any(part_of) {
                continue;
            }
            if thing.mine {
                let at = thing.rect;
                units.push(Unit {
                    thing,
                    parts: Vec::new(),
                    at,
                });
                continue;
            }
            let Some(parts) = self.parts(&thing, &format!("tidy {}", thing.name)) else {
                continue;
            };
            if let Some(at) = self.scene.room_of_theirs(&parts) {
                units.push(Unit { thing, parts, at });
            }
        }
        units
    }

    pub(super) fn tidy(&mut self, targets: &[String]) {
        let Some(found) = self.named(targets) else {
            return;
        };
        if let Some(theirs) = found.iter().find(|t| !t.mine)
            && !self.asked
        {
            let why = format!(
                "\"{}\" is theirs. Ask them, or, if they just asked you to tidy it, set they_asked",
                theirs.name
            );
            self.refuse("tidy", &why);
            return;
        }
        // Where they put a thing is theirs: tidying moves it, so they have to have asked.
        if let Some(put) = found.iter().find(|t| self.scene.is_placed(&t.id))
            && !self.asked
        {
            let why = format!(
                "they put \"{}\" where it is. Ask them, or, if they just asked you to tidy it, \
                 set they_asked",
                put.name
            );
            self.refuse("tidy", &why);
            return;
        }
        let units = self.units(found);
        if units.len() < 2 {
            self.refuse("tidy", "name two things or more, or a ring round them");
            return;
        }
        // Things of one kind are made the same size.
        let shaped = |u: &Unit| {
            u.parts.len() <= 1
                && matches!(
                    u.thing.kind,
                    ThingKind::Box | ThingKind::Circle | ThingKind::Diamond
                )
        };
        let sized: Vec<Rect> = units
            .iter()
            .map(|unit| {
                if !shaped(unit) {
                    return unit.at;
                }
                let alike = || {
                    units
                        .iter()
                        .filter(|o| shaped(o) && o.thing.kind == unit.thing.kind)
                };
                let width = alike().map(|o| o.at.width).fold(0.0, f64::max);
                let height = alike().map(|o| o.at.height).fold(0.0, f64::max);
                let (cx, cy) = unit.at.centre();
                Rect::new(cx - width / 2.0, cy - height / 2.0, width, height)
            })
            .collect();
        let things = self.scene.things();
        let asked: Vec<String> = targets
            .iter()
            .filter_map(|name| self.resolve(name))
            .map(|t| t.id)
            .collect();
        let tidied = |id: &str| {
            units
                .iter()
                .any(|u| u.thing.id == id || u.parts.iter().any(|p| p.id == id))
        };
        let spots = lined_up(&sized, gaps(&units, &things));
        let whole = spots.iter().copied().reduce(Rect::union);
        let under = things.iter().find(|t| {
            !tidied(&t.id)
                && !t.kind.joins()
                && t.kind != ThingKind::Ring
                && !whole.is_some_and(|w| t.rect.contains(w))
                && !asked.contains(&t.id)
                && spots.iter().any(|s| s.touches(t.rect, 0.0))
        });
        if let Some(under) = under {
            let why = format!(
                "it would put them on \"{}\"; name that too, or move it first",
                under.name
            );
            self.refuse("tidy", &why);
            return;
        }
        self.put_all(&units, &spots, &things);
    }

    /// Takes each unit to its place, in one go.
    fn put_all(&mut self, units: &[Unit], spots: &[Rect], things: &[Thing]) {
        let mut changes = Vec::new();
        let mut also = Vec::new();
        let mut moved = Vec::new();
        for (unit, spot) in units.iter().zip(spots) {
            moved.push((unit.thing.id.clone(), *spot));
            if unit.thing.mine {
                if let Some(item) = self.scene.item(&unit.thing.id) {
                    let mut mark = item.mark.clone();
                    mark.x = pixel(spot.x);
                    mark.y = pixel(spot.y);
                    mark.width = pixel(spot.width);
                    mark.height = pixel(spot.height);
                    self.book.moved_to(&unit.thing.id, &mark);
                    also.push(mark);
                }
                continue;
            }
            let (dx, dy) = (spot.x - unit.at.x, spot.y - unit.at.y);
            let resized = (pixel(spot.width), pixel(spot.height))
                != (pixel(unit.at.width), pixel(unit.at.height));
            changes.extend(unit.parts.iter().map(|part| Change {
                id: part.id.clone(),
                at: Some([pixel(part.x + dx), pixel(part.y + dy)]),
                size: resized.then(|| [pixel(spot.width), pixel(spot.height)]),
                ..Change::default()
            }));
        }
        also.extend(self.rerouted_to(&moved));
        changes.extend(tied(units, spots, things));
        let names: Vec<String> = units
            .iter()
            .map(|u| format!("\"{}\"", u.thing.name))
            .collect();
        let names = names.join(", ");
        if changes.is_empty() {
            // Only the agent's own: an ordinary move.
            let mut marks = also.into_iter();
            if let Some(first) = marks.next() {
                let id = (self.next)();
                self.made.push(id.clone());
                self.scene.change(id, self.sentence, first, marks.collect());
            }
        } else {
            self.adjust(changes, also, &names);
        }
        self.notes.push(format!("tidied {names}"));
    }
}

/// The arrows and lines that go from one of the things being tidied to another, each with the
/// two it joins: those that are tied, and the person's loose ones with an end at each.
fn links<'a>(units: &[Unit], things: &'a [Thing]) -> Vec<(&'a Thing, usize, usize)> {
    let held = |id: &String| {
        units
            .iter()
            .position(|u| u.thing.id == *id || u.parts.iter().any(|p| p.id == *id))
    };
    let at = |point: (f64, f64)| {
        units.iter().position(|unit| {
            let near = unit.at.grown(TIED_WITHIN);
            (near.x..=near.right()).contains(&point.0)
                && (near.y..=near.bottom()).contains(&point.1)
        })
    };
    things
        .iter()
        .filter(|t| t.kind.joins())
        .filter_map(|arrow| {
            let (from, to) = match &arrow.ends {
                [Some(from), Some(to)] => (held(from)?, held(to)?),
                [None, None] if !arrow.mine => {
                    (at(*arrow.path.first()?)?, at(*arrow.path.last()?)?)
                }
                _ => return None,
            };
            (from != to).then_some((arrow, from, to))
        })
        .collect()
}

/// The room between columns and between rows: little when nothing joins the things, as between
/// shapes of a plan when something does, and more where an arrow's words need it.
fn gaps(units: &[Unit], things: &[Thing]) -> (f64, f64) {
    let links = links(units, things);
    if links.is_empty() {
        return (SHAPE_GAP, SHAPE_GAP);
    }
    let start = (spots::GAP_X, spots::GAP_Y);
    links
        .iter()
        .fold(start, |(across, down), (arrow, from, to)| {
            let (Some(text), Some(a), Some(b)) = (&arrow.text, units.get(*from), units.get(*to))
            else {
                return (across, down);
            };
            let (ax, ay) = a.at.centre();
            let (bx, by) = b.at.centre();
            if (bx - ax).abs() >= (by - ay).abs() {
                let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
                let letters = f64::from(u16::try_from(longest).unwrap_or(u16::MAX));
                (across.max(room_for_words(letters * LETTER)), down)
            } else {
                let tall = f64::from(u16::try_from(text.lines().count()).unwrap_or(u16::MAX));
                (across, down.max(room_for_words(tall * LINE)))
            }
        })
}

/// The person's loose arrows with an end at each of two of the things being tidied: they are
/// tied to them, and go straight from one to the other.
fn tied(units: &[Unit], spots: &[Rect], things: &[Thing]) -> Vec<Change> {
    links(units, things)
        .into_iter()
        .filter(|(t, ..)| {
            !t.mine && t.kind == ThingKind::Arrow && t.ends.iter().all(Option::is_none)
        })
        .filter_map(|(arrow, from, to)| {
            let (a, b) = (spots.get(from)?, spots.get(to)?);
            let (start, end) = (edge(*a, b.centre()), edge(*b, a.centre()));
            Some(Change {
                id: arrow.id.clone(),
                at: Some([pixel(start.0), pixel(start.1)]),
                points: Some(vec![
                    [0, 0],
                    [pixel(end.0 - start.0), pixel(end.1 - start.1)],
                ]),
                ends: Some([
                    units.get(from)?.thing.id.clone(),
                    units.get(to)?.thing.id.clone(),
                ]),
                ..Change::default()
            })
        })
        .collect()
}

/// Where the line from the middle of `room` to `toward` leaves it.
fn edge(room: Rect, toward: (f64, f64)) -> (f64, f64) {
    let (cx, cy) = room.centre();
    let (dx, dy) = (toward.0 - cx, toward.1 - cy);
    let scale = (room.width / 2.0 / dx.abs())
        .min(room.height / 2.0 / dy.abs())
        .min(1.0);
    (dx.mul_add(scale, cx), dy.mul_add(scale, cy))
}
