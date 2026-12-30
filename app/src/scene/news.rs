//! What the person did to the board since the agent was last told, in words.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::talk::MOST_QUOTED;

use super::gesture::{self, Gesture, Meaning};
use super::things::{Thing, ThingKind};
use super::{Point, Rect, Scene};

/// The most changes remembered between two tellings.
const MOST_TOUCHED: usize = 200;
/// The most lines one telling holds.
const MOST_LINES: usize = 12;
/// How near the end of an arrow has to be to mean a thing.
const AT_END: f64 = 60.0;
/// How near a thing has to be to be "next to" another.
const NEXT_TO: f64 = 160.0;
/// How far a thing has to go to have been moved.
const MOVED: f64 = 24.0;
/// This many moves or erasures, or more, are told in one line.
const MERGED: usize = 3;
/// The most names one line lists.
const MOST_NAMED: usize = 4;
/// Said when a pasted image is too large to keep.
const LOST: &str = "an image they pasted is too large to keep: it is gone if the page reloads";
/// Said after anything read from a freehand stroke.
const GUESS: &str = " (guess)";

/// The things the person touched, each as it was when the agent was last told.
#[derive(Debug, Clone, Default)]
pub(crate) struct Changes {
    touched: Vec<(String, Option<Thing>)>,
    /// Changes past the most that are remembered.
    uncounted: usize,
    /// Images they pasted that are too large to keep.
    lost: usize,
}

/// What there is to tell.
#[derive(Debug, Clone, Default)]
pub(crate) struct Told {
    pub(crate) lines: Vec<String>,
    /// Something there is more than words can say.
    pub(crate) needs_picture: bool,
    /// To put it back, if it never reached the agent.
    pub(crate) held: Changes,
    /// What changed and is still there, for a picture of it.
    pub(crate) changed: Vec<String>,
}

/// Board text, quoted so that it can't be taken for anything else.
pub(super) fn quoted(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = flat.chars().take(MOST_QUOTED).collect();
    let cut = if short.len() < flat.len() { "…" } else { "" };
    format!("\"{}{cut}\"", short.replace('"', "'"))
}

/// A thing as the agent is told of it, saying whose it is.
pub(super) fn called(thing: &Thing) -> String {
    let whose = if thing.mine { "your" } else { "their" };
    format!("{whose} {}", quoted(&thing.name))
}

fn listed(names: &[String]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// What a thing may be said to be near to, or around: not lines, rings or freehand.
fn landmarks<'a>(things: &'a [Thing], but: &'a [String]) -> impl Iterator<Item = &'a Thing> {
    things
        .iter()
        .filter(move |thing| thing.kind.solid() && !but.contains(&thing.id))
}

/// The things whose middle is inside `rect`.
pub(super) fn inside<'a>(things: &'a [Thing], rect: Rect, but: &[String]) -> Vec<&'a Thing> {
    things
        .iter()
        .filter(|thing| thing.kind.solid() && !but.contains(&thing.id))
        .filter(|thing| rect.holds(thing.rect.centre()) && !thing.rect.contains(rect))
        .collect()
}

fn gap(a: Rect, b: Rect) -> f64 {
    let across = (a.x - b.right()).max(b.x - a.right()).max(0.0);
    let down = (a.y - b.bottom()).max(b.y - a.bottom()).max(0.0);
    across.hypot(down)
}

fn nearest<'a>(things: &'a [Thing], rect: Rect, but: &'a [String]) -> Option<&'a Thing> {
    landmarks(things, but)
        .map(|thing| (gap(thing.rect, rect), thing))
        .filter(|(far, _)| *far <= NEXT_TO)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, thing)| thing)
}

/// The thing the end of an arrow is at.
fn at_end<'a>(things: &'a [Thing], end: Point, but: &'a [String]) -> Option<&'a Thing> {
    landmarks(things, but)
        .map(|thing| (thing.rect.distance(end), thing))
        .filter(|(far, _)| *far <= AT_END)
        .min_by(|a, b| {
            // Inside two at once, the smaller one is meant.
            let area = |t: &Thing| t.rect.width * t.rect.height;
            a.0.total_cmp(&b.0)
                .then_with(|| area(a.1).total_cmp(&area(b.1)))
        })
        .map(|(_, thing)| thing)
}

/// Which part of the whole drawing a place is in.
pub(super) fn region(all: Rect, rect: Rect) -> &'static str {
    let (x, y) = rect.centre();
    let third = |value: f64, from: f64, size: f64| {
        if size < 1.0 || (value - from) / size > 0.66 {
            u8::from(size >= 1.0).saturating_mul(2)
        } else {
            u8::from((value - from) / size >= 0.33)
        }
    };
    match (third(y, all.y, all.height), third(x, all.x, all.width)) {
        (0, 0) => "top left",
        (0, 1) => "top",
        (0, _) => "top right",
        (1, 0) => "left",
        (1, 1) => "middle",
        (1, _) => "right",
        (_, 0) => "bottom left",
        (_, 1) => "bottom",
        _ => "bottom right",
    }
}

pub(super) fn everything(things: &[Thing]) -> Rect {
    things
        .iter()
        .map(|thing| thing.rect)
        .reduce(Rect::union)
        .unwrap_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0))
}

/// "next to your "API"", or where on the drawing it is.
fn whereabouts(things: &[Thing], rect: Rect, but: &[String]) -> String {
    nearest(things, rect, but).map_or_else(
        || format!("at the {}", region(everything(things), rect)),
        |thing| format!("next to {}", called(thing)),
    )
}

/// The things a ring goes round, or where it is.
fn around(things: &[Thing], rect: Rect, but: &[String]) -> Option<String> {
    let held: Vec<String> = inside(things, rect, but).into_iter().map(called).collect();
    (!held.is_empty()).then(|| format!("around {}", listed(&held)))
}

fn joining(
    things: &[Thing],
    what: &str,
    from: Option<&Thing>,
    to: Option<&Thing>,
    rect: Rect,
    but: &[String],
) -> String {
    match (from, to) {
        (Some(from), Some(to)) if from.id != to.id => {
            format!("drew {what} from {} to {}", called(from), called(to))
        }
        (_, Some(to)) => format!("drew {what} pointing at {}", called(to)),
        (Some(from), None) => format!("drew {what} from {}", called(from)),
        (None, None) => format!("drew {what} {}", whereabouts(things, rect, but)),
    }
}

/// A new line: underlining, striking through, or joining.
fn lined(things: &[Thing], from: Point, to: Point, rect: Rect, but: &[String]) -> String {
    let ends = (at_end(things, from, but), at_end(things, to, but));
    let flat = (to.1 - from.1).abs() < (to.0 - from.0).abs() * 0.2;
    if flat {
        let under = landmarks(things, but).find(|thing| {
            let gap = rect.centre().1 - thing.rect.bottom();
            (-12.0..36.0).contains(&gap)
                && (rect.centre().0 - thing.rect.centre().0).abs() < thing.rect.width * 0.4
                && rect.width < thing.rect.width * 1.6
        });
        if let Some(thing) = under {
            return format!("underlined {}", called(thing));
        }
    }
    let through = landmarks(things, but).find(|thing| {
        !thing.rect.holds(from) && !thing.rect.holds(to) && thing.rect.crossed_by(from, to)
    });
    if let Some(thing) = through {
        return format!("struck a line through {}", called(thing));
    }
    joining(things, "a line", ends.0, ends.1, rect, but)
}

/// "your "A", your "B" and 3 more".
fn some_of(things: &[&Thing]) -> String {
    let mut names: Vec<String> = things.iter().take(MOST_NAMED).map(|t| called(t)).collect();
    if things.len() > MOST_NAMED {
        let more = things.len().saturating_sub(MOST_NAMED);
        names.push(format!("{more} more"));
    }
    listed(&names)
}

/// The way all of these went, when it was the same way.
fn way(moves: &[(&Thing, &Thing)]) -> &'static str {
    let ways: Vec<&str> = moves
        .iter()
        .map(|(was, now)| {
            let (from, to) = (was.rect.centre(), now.rect.centre());
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
                (true, true, _) => " to the right",
                (true, false, _) => " to the left",
                (false, _, true) => " down",
                (false, _, false) => " up",
            }
        })
        .collect();
    match ways.first() {
        Some(first) if ways.iter().all(|way| way == first) => first,
        _ => "",
    }
}

/// What a freehand stroke is called, so that the agent can put something there.
fn named(things: &[Thing], rect: Rect, among: &[String]) -> String {
    things
        .iter()
        .find(|t| among.contains(&t.id) && rect.grown(1.0).holds(t.rect.centre()))
        .map_or_else(String::new, |t| format!(", {}", quoted(&t.name)))
}

/// "over your "Cache"" when it lies on something, else where it is.
fn lying(things: &[Thing], rect: Rect, but: &[String]) -> String {
    let under = landmarks(things, but)
        .find(|thing| thing.rect.shared(rect) > thing.rect.width * thing.rect.height * 0.2);
    under.map_or_else(
        || whereabouts(things, rect, but),
        |thing| format!("over {}", called(thing)),
    )
}

fn gestured(things: &[Thing], gesture: &Gesture, but: &[String]) -> (String, bool) {
    let rect = gesture.rect;
    match gesture.meaning {
        Meaning::Circle => around(things, rect, but).map_or_else(
            || {
                (
                    format!(
                        "drew a circle {}{}",
                        whereabouts(things, rect, but),
                        named(things, rect, but)
                    ),
                    false,
                )
            },
            |round| (format!("drew a circle {round}"), false),
        ),
        Meaning::Arrow { from, to } => (
            joining(
                things,
                "an arrow",
                at_end(things, from, but),
                at_end(things, to, but),
                rect,
                but,
            ),
            false,
        ),
        Meaning::Line { from, to } => (lined(things, from, to, rect, but), false),
        Meaning::Cross => {
            let under = landmarks(things, but).find(|thing| thing.rect.holds(rect.centre()));
            let text = under.map_or_else(
                || format!("drew a cross {}", whereabouts(things, rect, but)),
                |thing| format!("crossed out {}", called(thing)),
            );
            (text, false)
        }
        Meaning::Drawing => (
            format!(
                "made a drawing by hand {}{}",
                lying(things, rect, but),
                named(things, rect, but)
            ),
            true,
        ),
    }
}

/// One new thing that isn't freehand.
fn added(things: &[Thing], thing: &Thing, but: &[String]) -> (String, bool) {
    let rect = thing.rect;
    let text = match thing.kind {
        ThingKind::Text => format!(
            "wrote {} {}",
            quoted(thing.text.as_deref().unwrap_or("")),
            whereabouts(things, rect, but)
        ),
        ThingKind::Image => format!("pasted an image {}", whereabouts(things, rect, but)),
        ThingKind::Arrow | ThingKind::Line => {
            let [from, to] = &thing.ends;
            let end = |id: &Option<String>, at: Option<&Point>| {
                id.as_ref()
                    .and_then(|id| things.iter().find(|t| t.id == *id))
                    .or_else(|| at.and_then(|at| at_end(things, *at, but)))
            };
            let what = if thing.kind == ThingKind::Arrow {
                "an arrow"
            } else {
                "a line"
            };
            let mut line = joining(
                things,
                what,
                end(from, thing.path.first()),
                end(to, thing.path.last()),
                rect,
                but,
            );
            if let Some(words) = &thing.text {
                line = format!("{line}, saying {}", quoted(words));
            }
            line
        }
        _ => {
            let what = format!("a {}", thing.kind.word());
            let words = thing
                .text
                .as_ref()
                .map_or_else(String::new, |words| format!(" saying {}", quoted(words)));
            let place = around(things, rect, but).unwrap_or_else(|| whereabouts(things, rect, but));
            format!("drew {what}{words} {place}")
        }
    };
    (text, thing.kind == ThingKind::Image)
}

/// Where something went, seen from the nearest other thing.
fn moved_to(things: &[Thing], was: Rect, now: &Thing) -> String {
    let but = [now.id.clone()];
    let near = landmarks(things, &but)
        .map(|thing| (gap(thing.rect, now.rect), thing))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(far, _)| *far <= NEXT_TO * 1.5);
    let Some((_, near)) = near else {
        let (from, to) = (was.centre(), now.rect.centre());
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let way = if dx.abs() > dy.abs() {
            if dx > 0.0 {
                "to the right"
            } else {
                "to the left"
            }
        } else if dy > 0.0 {
            "down"
        } else {
            "up"
        };
        return way.to_owned();
    };
    let ((x, y), (ox, oy)) = (now.rect.centre(), near.rect.centre());
    let across = (x - ox) / (now.rect.width + near.rect.width).max(1.0);
    let down = (y - oy) / (now.rect.height + near.rect.height).max(1.0);
    let side = if near.rect.holds((x, y)) {
        "into"
    } else if across.abs() > down.abs() {
        if across > 0.0 { "right of" } else { "left of" }
    } else if down > 0.0 {
        "below"
    } else {
        "above"
    };
    format!("{side} {}", called(near))
}

fn altered(things: &[Thing], was: &Thing, now: &Thing) -> Option<String> {
    // Said by whose it was before they touched it.
    let name = called(was);
    if was.text != now.text {
        return Some(now.text.as_ref().map_or_else(
            || format!("took the words off {name}"),
            |words| format!("changed the words on {name} to {}", quoted(words)),
        ));
    }
    let (from, to) = (was.rect.centre(), now.rect.centre());
    let resized = (was.rect.width - now.rect.width).abs() > MOVED
        || (was.rect.height - now.rect.height).abs() > MOVED;
    if resized {
        Some(format!("resized {name}"))
    } else if (from.0 - to.0).hypot(from.1 - to.1) > MOVED {
        Some(format!("moved {name} {}", moved_to(things, was.rect, now)))
    } else {
        None
    }
}

impl Scene {
    /// An image they pasted is too large to keep. The agent is told with the next news.
    pub(crate) const fn image_lost(&mut self) {
        self.news.lost = self.news.lost.saturating_add(1);
    }

    /// Remembers how things were before the person first touches them. The board is read once,
    /// however many there are.
    pub(super) fn news_about(&mut self, units: &[String]) {
        let mut known: BTreeSet<String> =
            self.news.touched.iter().map(|(id, _)| id.clone()).collect();
        let new: Vec<&String> = units
            .iter()
            .filter(|u| known.insert((*u).clone()))
            .collect();
        if new.is_empty() {
            return;
        }
        let things = self.every(true);
        let mut was: BTreeMap<&str, &Thing> = BTreeMap::new();
        for thing in &things {
            was.insert(&thing.id, thing);
        }
        for unit in new {
            if self.news.touched.len() >= MOST_TOUCHED {
                self.news.uncounted = self.news.uncounted.saturating_add(1);
                continue;
            }
            let before = was.get(unit.as_str()).map(|thing| (*thing).clone());
            self.news.touched.push((unit.clone(), before));
        }
    }

    /// Tells what the person has done since the last telling, and forgets it.
    pub(crate) fn tell(&mut self) -> Told {
        let held = std::mem::take(&mut self.news);
        if held.touched.is_empty() && held.lost == 0 {
            return Told::default();
        }
        let things = self.things();
        let by_id: BTreeMap<&str, &Thing> = things.iter().map(|t| (t.id.as_str(), t)).collect();
        let now = |id: &str| by_id.get(id).copied();
        let new: Vec<&Thing> = held
            .touched
            .iter()
            .filter(|(_, was)| was.is_none())
            .filter_map(|(id, _)| now(id))
            .collect();
        let new_ids: Vec<String> = new.iter().map(|thing| thing.id.clone()).collect();
        let mut lines = Vec::new();
        let mut needs_picture = false;
        let (mut moves, mut erased) = (Vec::new(), Vec::new());
        for (id, was) in &held.touched {
            match (was, now(id)) {
                (Some(was), None) => erased.push(was),
                (Some(was), Some(is)) => {
                    let only_shifted = was.text == is.text
                        && (was.rect.width - is.rect.width).abs() <= MOVED
                        && (was.rect.height - is.rect.height).abs() <= MOVED;
                    let (from, goal) = (was.rect.centre(), is.rect.centre());
                    if only_shifted && (from.0 - goal.0).hypot(from.1 - goal.1) > MOVED {
                        moves.push((was, is));
                    } else {
                        lines.extend(altered(&things, was, is));
                    }
                }
                (None, Some(is)) if is.kind != ThingKind::Drawing => {
                    let (line, picture) = added(&things, is, std::slice::from_ref(id));
                    needs_picture |= picture;
                    lines.push(line);
                }
                _ => {}
            }
        }
        if moves.len() >= MERGED {
            let went: Vec<&Thing> = moves.iter().map(|(was, _)| *was).collect();
            lines.push(format!(
                "moved {} things{}: {}",
                went.len(),
                way(&moves),
                some_of(&went)
            ));
        } else {
            lines.extend(
                moves
                    .iter()
                    .filter_map(|(was, is)| altered(&things, was, is)),
            );
        }
        if erased.len() >= MERGED {
            lines.push(format!(
                "erased {} things: {}",
                erased.len(),
                some_of(&erased)
            ));
        } else {
            lines.extend(erased.iter().map(|was| format!("erased {}", called(was))));
        }
        let strokes: Vec<Vec<Point>> = new
            .iter()
            .filter(|thing| thing.kind == ThingKind::Drawing)
            .map(|thing| thing.path.clone())
            .collect();
        for gesture in gesture::read(&strokes) {
            let (line, picture) = gestured(&things, &gesture, &new_ids);
            needs_picture |= picture;
            // Freehand is always a reading of what they meant.
            lines.push(format!("{line}{GUESS}"));
        }
        // A sketch of several bare shapes is more than a list of them says.
        let bare = new
            .iter()
            .filter(|thing| thing.kind.solid() && thing.text.is_none())
            .count();
        needs_picture |= bare >= 3;
        let cut = lines.len().saturating_sub(MOST_LINES);
        lines.truncate(MOST_LINES);
        let more = cut.saturating_add(held.uncounted);
        if more > 0 {
            lines.push(format!("and {more} more changes"));
            needs_picture = true;
        }
        if held.lost > 0 {
            lines.push(LOST.to_owned());
        }
        let changed: Vec<String> = held.touched.iter().map(|(id, _)| id.clone()).collect();
        Told {
            lines,
            needs_picture,
            held,
            changed,
        }
    }

    /// What was told never arrived, so it is to be told again.
    pub(crate) fn untell(&mut self, held: Changes) {
        let newer = std::mem::replace(&mut self.news, held);
        self.news.uncounted = self.news.uncounted.saturating_add(newer.uncounted);
        self.news.lost = self.news.lost.saturating_add(newer.lost);
        for (id, was) in newer.touched {
            if !self.news.touched.iter().any(|(known, _)| *known == id) {
                self.news.touched.push((id, was));
            }
        }
    }
}
