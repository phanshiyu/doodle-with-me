//! What moves over when something needs room: the agent's own things, for a new one or for one
//! that grows. The person's things never do.

use std::collections::BTreeMap;

use super::spots::{self, World};
use super::{Plan, holder, takes_room, world};
use crate::app::layout::{Diagram, SHAPE_GAP, list_size, unwrap_row, wrap_row};
use crate::domain::page::{Kind, Mark};
use crate::domain::talk::Side;
use crate::scene::{Rect, Thing, ThingKind, cells_of, pixel};

/// The most times one thing is pushed on before it is given up as impossible.
const PUSHES: usize = 500;
/// How far apart the places are that are tried for a thing that has to go elsewhere, and how many
/// of them each way.
const STEP: (f64, f64) = (40.0, 30.0);
const TRIES: i32 = 40;

/// A thing that has grown, or been pushed: where it was, and how far it goes.
#[derive(Debug, Clone, Copy)]
struct Push {
    was: Rect,
    now: Rect,
    by: (f64, f64),
}

/// How the board takes a thing that needs `now` where it had `was`.
struct Room {
    /// How far each thing in the way goes.
    pushed: BTreeMap<String, (f64, f64)>,
    /// What holds the grown thing, made larger.
    holder: Option<(String, Rect)>,
}

/// Whether growing or moving from `was` to `now` brings a thing too near `other`, or further
/// over it.
fn runs_into(was: Rect, now: Rect, other: Rect) -> bool {
    let near = |at: Rect| at.touches(other, SHAPE_GAP - 1.0);
    now.shared(other) > was.shared(other) || (near(now) && !near(was))
}

const fn moved(rect: Rect, (dx, dy): (f64, f64)) -> Rect {
    Rect::new(rect.x + dx, rect.y + dy, rect.width, rect.height)
}

impl<N: FnMut() -> String> Plan<'_, N> {
    /// Whether the app may move it by itself: it is the agent's, and the person did not put it
    /// where it is.
    fn movable(&self, thing: &Thing) -> bool {
        thing.mine && !self.scene.is_placed(&thing.id)
    }

    /// Moves the agent's own things to the right of, or under, the place a new one should have,
    /// when that opens it. Nothing of the person's moves, and nothing of a diagram.
    pub(super) fn make_way(
        &mut self,
        size: (f64, f64),
        way: Side,
        anchor: &Thing,
        gap: f64,
        what: &str,
    ) -> Option<Rect> {
        if !matches!(way, Side::RightOf | Side::Below) {
            return None;
        }
        let slot = spots::beside(size, way, anchor.rect, gap, &World::default());
        let by = if way == Side::RightOf {
            (size.0 + gap, 0.0)
        } else {
            (0.0, size.1 + spots::GAP_Y)
        };
        let things = self.scene.things();
        let planned = self.planned();
        let goes = |t: &Thing| {
            self.movable(t)
                && !t.kind.joins()
                && takes_room(t.kind)
                && t.id != anchor.id
                && !planned.contains(&t.id)
                && if way == Side::RightOf {
                    t.rect.x >= slot.x - 1.0
                } else {
                    t.rect.y >= slot.y - 1.0
                }
        };
        let going: Vec<(&Thing, Rect)> = things
            .iter()
            .filter(|t| goes(t))
            .map(|t| (t, moved(t.rect, by)))
            .collect();
        let stays: Vec<Rect> = things
            .iter()
            .filter(|t| takes_room(t.kind) && !going.iter().any(|(m, _)| m.id == t.id))
            .map(|t| t.rect)
            .chain(self.diagram_rooms())
            .collect();
        let near = |a: Rect, b: Rect| a.grown(SHAPE_GAP - 1.0).shared(b) > 0.0;
        let open = !going.is_empty()
            && !stays.iter().any(|s| near(slot, *s))
            && !going
                .iter()
                .any(|(_, to)| stays.iter().any(|s| near(*to, *s)));
        if !open {
            return None;
        }
        let pushed = going.iter().map(|(t, _)| (t.id.clone(), by)).collect();
        let mut marks = self.slid(&pushed);
        let mut also = self.rerouted(&marks);
        if marks.is_empty() {
            return None;
        }
        let first = marks.remove(0);
        also.splice(0..0, marks);
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, first, also);
        self.notes.push(format!(
            "moved {} along to make room for \"{what}\"",
            quoted(going.iter().map(|(t, _)| t.name.as_str()))
        ));
        Some(slot)
    }

    /// The shapes that show a part of a diagram: they stand where its plan has them.
    fn planned(&self) -> Vec<String> {
        self.book
            .diagrams
            .iter()
            .flat_map(Diagram::shapes)
            .collect()
    }

    /// The marks of things pushed along, with all they hold.
    fn slid(&self, pushed: &BTreeMap<String, (f64, f64)>) -> Vec<Mark> {
        self.scene
            .items()
            .iter()
            .filter(|item| !item.mark.kind.joins() && item.mark.kind != Kind::Ring)
            .filter_map(|item| {
                let shape = &item.mark.shape;
                let (dx, dy) = pushed.get(shape).or_else(|| {
                    let around = self.scene.around(shape);
                    around.iter().find_map(|outer| pushed.get(outer))
                })?;
                Some(item.mark.shifted(pixel(*dx), pixel(*dy)))
            })
            .collect()
    }

    /// Where the agent's own things go so that `thing` can take `now`. Err names what is in the
    /// way and can't go.
    fn room_for(&self, things: &[Thing], thing: &Thing, now: Rect) -> Result<Room, String> {
        let was = thing.rect;
        // What takes no more room than it had needs nothing to move.
        if was.contains(now) {
            return Ok(Room {
                pushed: BTreeMap::new(),
                holder: None,
            });
        }
        let held_by = holder(things, thing);
        let planned = self.planned();
        let theirs_on = |t: &Thing| {
            things.iter().any(|o| {
                !self.movable(o)
                    && if o.kind.joins() {
                        o.ends.iter().flatten().any(|end| *end == t.id)
                    } else {
                        o.rect.shared(t.rect) > 0.0 && !o.rect.contains(t.rect)
                    }
            })
        };
        // What lies beside it: in the same box, and not round it or in it.
        let level = |t: &Thing| t.inside.first() == thing.inside.first();
        let others: Vec<&Thing> = things
            .iter()
            .filter(|t| t.id != thing.id && takes_room(t.kind) && level(t))
            .filter(|t| held_by.is_none_or(|h| h.id != t.id) && !t.rect.contains(was))
            // What already lies on it, theirs or a sketch of the agent's, was put there.
            .filter(|t| (self.movable(t) && t.kind != ThingKind::Path) || was.shared(t.rect) <= 0.0)
            .collect();
        let rooms: Vec<Rect> = self
            .book
            .diagrams
            .iter()
            .filter_map(Diagram::room)
            .collect();
        let mut pushed: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        let mut queue = vec![(
            thing.id.clone(),
            Push {
                was,
                now,
                by: (
                    (now.width - was.width).max(0.0),
                    (now.height - was.height).max(0.0),
                ),
            },
        )];
        let mut left = PUSHES;
        while let Some((pusher, push)) = queue.pop() {
            for other in others.iter().filter(|t| t.id != pusher) {
                let by = pushed.get(&other.id).copied().unwrap_or_default();
                let at = moved(other.rect, by);
                if !runs_into(push.was, push.now, at) {
                    continue;
                }
                let stuck = || other.name.clone();
                if !self.movable(other) || planned.contains(&other.id) || theirs_on(other) {
                    return Err(stuck());
                }
                // Along the way that keeps it on the side it was.
                let (from, rect) = (push.was, other.rect);
                let right = push.by.0 > 0.0 && rect.x >= from.right() - 1.0;
                let down = push.by.1 > 0.0 && rect.y >= from.bottom() - 1.0;
                let to = if right || (!down && push.by.0 > 0.0 && rect.x > from.x) {
                    let need = push.now.right() + SHAPE_GAP - rect.x;
                    (by.0.max(push.by.0).max(need), by.1)
                } else if down || (push.by.1 > 0.0 && rect.y > from.y) {
                    let need = push.now.bottom() + SHAPE_GAP - rect.y;
                    (by.0, by.1.max(push.by.1).max(need))
                } else {
                    return Err(stuck());
                };
                left = left.checked_sub(1).ok_or_else(stuck)?;
                let there = moved(rect, to);
                // Parts of a plan that are still to be shown have their room too.
                if rooms.iter().any(|r| there.shared(*r) > rect.shared(*r)) {
                    return Err(stuck());
                }
                pushed.insert(other.id.clone(), to);
                queue.push((
                    other.id.clone(),
                    Push {
                        was: rect,
                        now: there,
                        by: to,
                    },
                ));
            }
        }
        let holder = match held_by {
            None => None,
            Some(outer) => self.holder_for(things, thing, outer, now, &pushed)?,
        };
        Ok(Room { pushed, holder })
    }

    /// What `outer` has to be to still hold the grown thing and what it pushed, when that covers
    /// nothing outside it. The person's frame stays as it is.
    fn holder_for(
        &self,
        things: &[Thing],
        thing: &Thing,
        outer: &Thing,
        now: Rect,
        pushed: &BTreeMap<String, (f64, f64)>,
    ) -> Result<Option<(String, Rect)>, String> {
        let wanted = things
            .iter()
            .filter_map(|t| pushed.get(&t.id).map(|by| moved(t.rect, *by)))
            .fold(now, Rect::union);
        if outer.rect.contains(wanted) {
            return Ok(None);
        }
        let stuck = || outer.name.clone();
        let grown = outer.rect.union(wanted.grown(spots::EDGE));
        let in_the_way = things.iter().any(|t| {
            t.id != outer.id
                && t.id != thing.id
                && takes_room(t.kind)
                && !t.inside.contains(&outer.id)
                && !outer.rect.contains(t.rect)
                && !t.rect.contains(outer.rect)
                && runs_into(outer.rect, grown, t.rect)
        });
        let further = holder(things, outer).is_some_and(|h| !h.rect.contains(grown));
        if !self.movable(outer) || self.planned().contains(&outer.id) || in_the_way || further {
            return Err(stuck());
        }
        Ok(Some((outer.id.clone(), grown)))
    }

    /// The free place for a thing of this size that is nearest to where it was.
    fn elsewhere(&self, things: &[Thing], thing: &Thing, size: (f64, f64)) -> Rect {
        let but: Vec<String> = things
            .iter()
            .filter(|t| t.id == thing.id || t.ends.iter().flatten().any(|end| *end == thing.id))
            .map(|t| t.id.clone())
            .collect();
        let mut taken = world(things, &but);
        taken.kept_off = self.diagram_rooms();
        let mut offsets: Vec<(i32, i32)> = (-TRIES..=TRIES)
            .flat_map(|x| (-TRIES..=TRIES).map(move |y| (x, y)))
            .collect();
        let at = |(x, y): (i32, i32)| {
            Rect::new(
                STEP.0.mul_add(f64::from(x), thing.rect.x),
                STEP.1.mul_add(f64::from(y), thing.rect.y),
                size.0,
                size.1,
            )
        };
        // The nearest first; of two as near, under it or to its right.
        offsets.sort_by_key(|&(x, y)| {
            let (dx, dy) = (
                pixel(STEP.0 * f64::from(x)).saturating_abs(),
                pixel(STEP.1 * f64::from(y)).saturating_abs(),
            );
            (
                dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)),
                y.saturating_neg(),
                x.saturating_neg(),
            )
        });
        offsets
            .into_iter()
            .map(at)
            .find(|spot| taken.free(*spot))
            .unwrap_or_else(|| spots::below_all(size, &taken))
    }

    /// What to do when a thing that has grown has no room where it is: where they put it, it
    /// grows over what is in the way; else it goes where there is room. Says which.
    fn no_room(
        &self,
        things: &[Thing],
        thing: &Thing,
        (name, now): (&str, Rect),
        new: &mut Mark,
    ) -> (Room, String) {
        let none = || Room {
            pushed: BTreeMap::new(),
            holder: None,
        };
        // Where they put it is theirs: it grows there, over what is in the way.
        if self.scene.is_placed(&thing.id) {
            let said = format!(
                "\"{}\" grew where they put it, and \"{name}\" is in the way",
                thing.name
            );
            return (none(), said);
        }
        let spot = self.elsewhere(things, thing, (now.width, now.height));
        new.x = pixel(spot.x);
        new.y = pixel(spot.y);
        let cell = cells_of(spot);
        let to = if cell == cells_of(thing.rect) {
            "over".to_owned()
        } else {
            format!("to {}", cell.name())
        };
        let said = format!(
            "moved \"{}\" {to}, since it grew and \"{name}\" is in the way",
            thing.name
        );
        (none(), said)
    }

    /// Puts changed lines on a list. A list that grows gets its room in the same change: the
    /// agent's things in the way move over; failing that it only grows downwards; failing that it
    /// goes where there is room.
    pub(super) fn resize(&mut self, thing: &Thing, mut new: Mark) {
        let things = self.scene.things();
        let was = thing.rect;
        let holds = things.iter().any(|t| t.inside.contains(&thing.id));
        let sized = |new: &mut Mark, wide: f64| {
            let (width, height) = list_size(&new.label, &new.rows);
            new.width = pixel(wide.max(width));
            new.height = pixel(if holds {
                height.max(was.height)
            } else {
                height
            });
            Rect::of(new)
        };
        let mut now = sized(&mut new, was.width);
        let mut room = self.room_for(&things, thing, now);
        let mut blocked = None;
        if let Err(name) = &room
            && now.width > was.width
        {
            let mut narrow = new.clone();
            narrow.rows = narrow
                .rows
                .iter()
                .map(|row| wrap_row(&unwrap_row(row), was.width))
                .collect();
            let at = sized(&mut narrow, was.width);
            // A word too long to break would still make it wider.
            if at.width <= was.width
                && let Ok(found) = self.room_for(&things, thing, at)
            {
                blocked = Some(format!(
                    "\"{}\" grew downwards only, since \"{name}\" is in the way",
                    thing.name
                ));
                (new, now, room) = (narrow, at, Ok(found));
            }
        }
        let room = room.unwrap_or_else(|name| {
            let (room, said) = self.no_room(&things, thing, (&name, now), &mut new);
            blocked = Some(said);
            room
        });
        let left_its_box = Rect::of(&new).x.total_cmp(&was.x).is_ne()
            || Rect::of(&new).y.total_cmp(&was.y).is_ne();
        let names = quoted(
            things
                .iter()
                .filter(|t| room.pushed.contains_key(&t.id))
                .map(|t| t.name.as_str()),
        );
        let mut others = self.slid(&room.pushed);
        if let Some((id, grown)) = &room.holder
            && let Some(item) = self.scene.item(id)
        {
            let mut mark = item.mark.clone();
            mark.x = pixel(grown.x);
            mark.y = pixel(grown.y);
            mark.width = pixel(grown.width);
            mark.height = pixel(grown.height);
            others.push(mark);
        }
        let mut all = vec![new.clone()];
        all.extend(others.iter().cloned());
        let mut also = self.rerouted(&all);
        also.splice(0..0, others);
        let id = (self.next)();
        self.made.push(id.clone());
        self.scene.change(id, self.sentence, new.clone(), also);
        if left_its_box {
            self.scene.put_inside(&thing.id, None);
        }
        self.book.moved_to(&thing.id, &new);
        if !room.pushed.is_empty() {
            self.notes.push(format!(
                "moved {names} along to make room for \"{}\"",
                thing.name
            ));
        }
        self.notes.extend(blocked);
    }
}

/// Names, each in quotes, one after another.
fn quoted<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ")
}
