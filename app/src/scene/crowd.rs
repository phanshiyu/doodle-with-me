//! Lines that are too close to something: arrows that run side by side, an arrow along a thing or
//! the border of an area, an arrow through an area it has no part in, and the words of an arrow
//! near another line. A pure function of the board's things.
//!
//! The limits are the owner's, from beta 12: 32 px between two arrows that run together is the
//! wish, 24 the least. Nothing here moves anything. The layout tries to keep them, the faults
//! of the agent's own drawing name them, and the evals count them.

use super::detour::way_round;
use super::own::quoted;
use super::things::Thing;
use super::{Point, Rect};

/// The least room between two arrows that run the same way for `RUN` or more.
pub(crate) const APART: f64 = 24.0;
/// The room wished for.
pub(crate) const WISHED: f64 = 32.0;
/// Shorter than this, two arrows may stand 16 px apart, as where two arrive at one side.
pub(crate) const RUN: f64 = 40.0;
/// The least room between an arrow and the side of a thing it doesn't join.
pub(crate) const BY_THING: f64 = 24.0;
/// The least room between an arrow and the border of an area it runs along.
pub(crate) const BY_AREA: f64 = 16.0;
/// How far an arrow may be inside the room of a thing it passes before it counts.
const GRAZE: f64 = 8.0;
/// The room kept round the words of an arrow.
pub(crate) const AROUND_WORDS: f64 = 8.0;
/// Where lines are as good as parallel: the sine of the angle between them.
const PARALLEL: f64 = 0.1;

/// What kind of closeness it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Close {
    /// Two arrows side by side.
    Arrows,
    /// An arrow along a thing, or the border of an area.
    Beside,
    /// An arrow through an area it has no part in, where a way round is not much longer.
    Through,
    /// The words of an arrow near another arrow or a thing.
    Words,
}

/// One closeness, of an arrow and another arrow, a thing or an area.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Crowded {
    pub(crate) kind: Close,
    /// The arrow, then what it is close to.
    pub(crate) ids: [String; 2],
    pub(crate) names: [String; 2],
    /// How far apart they are at the closest, in pixels.
    pub(crate) gap: f64,
    /// For how long, in pixels.
    pub(crate) run: f64,
}

/// The counts of a board, for the evals.
#[cfg(test)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Measure {
    pub(crate) arrows: usize,
    /// Pairs of arrows under `APART` for `RUN` or more.
    pub(crate) close_pairs: usize,
    /// Their length under `APART`, all together.
    pub(crate) close_px: f64,
    /// Pairs under `WISHED` for `RUN` or more, which includes those above.
    pub(crate) wish_pairs: usize,
    pub(crate) beside: usize,
    /// Arrows through an area that isn't theirs, however long the way round.
    pub(crate) through: usize,
    /// Of those, the ones that have a way round at most half as long again.
    pub(crate) avoidable: usize,
    pub(crate) near_words: usize,
    /// Words that don't stand on their own arrow.
    pub(crate) words_off: usize,
}

/// A way as straight stretches: points on a line with their neighbours are dropped.
fn stretches(path: &[Point]) -> Vec<(Point, Point)> {
    let mut points: Vec<Point> = Vec::with_capacity(path.len());
    for &p in path {
        if points
            .last()
            .is_some_and(|l| (l.0 - p.0).hypot(l.1 - p.1) < 0.5)
        {
            continue;
        }
        if let [.., a, b] = points.as_slice() {
            let side = (b.0 - a.0).mul_add(p.1 - a.1, -((b.1 - a.1) * (p.0 - a.0)));
            let ahead = (b.0 - a.0).mul_add(p.0 - b.0, (b.1 - a.1) * (p.1 - b.1)) > 0.0;
            if side.abs() < 1.0 && ahead {
                points.pop();
            }
        }
        points.push(p);
    }
    points
        .windows(2)
        .filter_map(|w| match w {
            [a, b] => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

/// How far two stretches that run the same way lie side by side, with the mean distance between
/// them over that. `None` where they don't run the same way or don't overlap.
fn beside_each((p, q): (Point, Point), (r, s): (Point, Point)) -> Option<(f64, f64)> {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let (ex, ey) = (s.0 - r.0, s.1 - r.1);
    let (la, lb) = (dx.hypot(dy), ex.hypot(ey));
    if la < 1.0 || lb < 1.0 || dx.mul_add(ey, -(dy * ex)).abs() > PARALLEL * la * lb {
        return None;
    }
    let (ux, uy) = (dx / la, dy / la);
    let along = |a: Point| (a.0 - p.0).mul_add(ux, (a.1 - p.1) * uy);
    let off = |a: Point| ((a.0 - p.0).mul_add(-uy, (a.1 - p.1) * ux)).abs();
    let (from, to) = (
        along(r).min(along(s)).max(0.0),
        along(r).max(along(s)).min(la),
    );
    (to > from).then(|| (to - from, f64::midpoint(off(r), off(s))))
}

/// The two arrows' closeness: the longest run side by side under `limit`, the length of all runs
/// under it, and the closest they come.
fn side_by_side(a: &[Point], b: &[Point], limit: f64) -> Option<(f64, f64, f64)> {
    let (mut longest, mut total, mut closest) = (0.0_f64, 0.0_f64, f64::INFINITY);
    let theirs = stretches(b);
    for one in stretches(a) {
        let mut here = 0.0;
        for &other in &theirs {
            if let Some((run, gap)) = beside_each(one, other)
                && gap < limit
            {
                here += run;
                closest = closest.min(gap);
            }
        }
        longest = longest.max(here);
        total += here;
    }
    (longest > 0.0).then_some((longest, total, closest))
}

/// How much of a stretch lies within `room` of a rectangle's outside, and how near it comes.
fn near_rect((a, b): (Point, Point), rect: Rect, room: f64) -> Option<(f64, f64)> {
    let zone = rect.grown(room);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, a.0 - zone.x),
        (dx, zone.right() - a.0),
        (-dy, a.1 - zone.y),
        (dy, zone.bottom() - a.1),
    ] {
        if p.abs() < f64::EPSILON {
            if q <= 0.0 {
                return None;
            }
        } else if p < 0.0 {
            enter = enter.max(q / p);
        } else {
            leave = leave.min(q / p);
        }
    }
    if enter >= leave {
        return None;
    }
    let long = dx.hypot(dy);
    let mut closest = f64::INFINITY;
    for step in 0..=8_u8 {
        let t = enter + (leave - enter) * f64::from(step) / 8.0;
        closest = closest.min(rect.distance((dx.mul_add(t, a.0), dy.mul_add(t, a.1))));
    }
    Some(((leave - enter) * long, closest))
}

/// Whether a thing is one of an arrow's ends, or holds one, or is held by one.
fn joined(arrow: &Thing, thing: &Thing, all: &[Thing]) -> bool {
    arrow.ends.iter().flatten().any(|id| {
        *id == thing.id
            || thing.inside.contains(id)
            || all
                .iter()
                .find(|t| t.id == *id)
                .is_some_and(|end| end.inside.contains(&thing.id))
    })
}

/// Whether an area is one an arrow has a part in: it holds an end, or is one.
fn theirs(arrow: &Thing, area: &Thing, all: &[Thing]) -> bool {
    joined(arrow, area, all) || arrow.inside.contains(&area.id)
}

/// An area: a titled box with things in it, not a list, whose lines are its own words.
const fn is_area(thing: &Thing) -> bool {
    thing.titled && thing.rows.is_empty() && thing.kind.solid()
}

const fn is_arrow(thing: &Thing) -> bool {
    thing.kind.joins() && thing.path.len() >= 2
}

/// The four sides of a rectangle.
fn sides(r: Rect) -> [(Point, Point); 4] {
    let (left, top, right, bottom) = (r.x, r.y, r.right(), r.bottom());
    [
        ((left, top), (right, top)),
        ((left, bottom), (right, bottom)),
        ((left, top), (left, bottom)),
        ((right, top), (right, bottom)),
    ]
}

/// The rule a closeness is called by, in a fault and in `look`.
pub(crate) const fn rule(kind: Close) -> &'static str {
    match kind {
        Close::Arrows => "crowded",
        Close::Beside => "beside",
        Close::Through => "round",
        Close::Words => "near_words",
    }
}

/// An arrow by its two ends, such as "Search service → Fare service", or by its own name when an
/// end is on nothing.
pub(crate) fn by_ends(arrow: &Thing, things: &[Thing]) -> String {
    let end = |id: &Option<String>| {
        id.as_ref()
            .and_then(|id| things.iter().find(|t| t.id == *id))
            .map(|t| t.name.clone())
    };
    match (end(&arrow.ends[0]), end(&arrow.ends[1])) {
        (Some(from), Some(to)) => quoted(&format!("{from} \u{2192} {to}")),
        _ => quoted(&arrow.name),
    }
}

/// What a thing is called in a sentence about a closeness: an arrow by its ends, anything else
/// by its name.
fn called(thing: &Thing, things: &[Thing]) -> String {
    if is_arrow(thing) {
        by_ends(thing, things)
    } else {
        quoted(&thing.name)
    }
}

/// Whole pixels, for a sentence.
fn px(length: f64) -> String {
    format!("{:.0}", length.max(0.0))
}

/// What is wrong, as a sentence that says "would": the distance and the length for lines that
/// run side by side, and the least that is asked.
pub(crate) fn describe(found: &Crowded, things: &[Thing]) -> String {
    let find = |id: &String| things.iter().find(|t| t.id == *id);
    let (Some(arrow), Some(other)) = (find(&found.ids[0]), find(&found.ids[1])) else {
        return format!(
            "{} would be too close to {}",
            quoted(&found.names[0]),
            quoted(&found.names[1])
        );
    };
    let (one, two) = (called(arrow, things), called(other, things));
    match found.kind {
        Close::Arrows => format!(
            "{one} would run {} px from {two} for {} px; arrows that run together keep {} px apart, and {} where there is room",
            px(found.gap),
            px(found.run),
            px(APART),
            px(WISHED),
        ),
        Close::Beside if is_area(other) => format!(
            "{one} would run {} px from the border of {two} for {} px; an arrow keeps {} px from the border of an area it doesn't join",
            px(found.gap),
            px(found.run),
            px(BY_AREA),
        ),
        Close::Beside => format!(
            "{one} would run {} px from {two} for {} px; an arrow keeps {} px from a thing it doesn't join",
            px(found.gap),
            px(found.run),
            px(BY_THING),
        ),
        Close::Through => format!(
            "{one} would run through the area {two}, which it has no part in, where a way round is not much longer"
        ),
        Close::Words => format!(
            "the words on {one} would be within {} px of {two}; words keep {} px from other lines and things",
            px(AROUND_WORDS),
            px(AROUND_WORDS),
        ),
    }
}

/// What to change, for `look`, when nothing is known of the board's room.
pub(crate) fn mend(found: &Crowded) -> String {
    match found.kind {
        Close::Arrows => "move one of their ends, or give one arrow another way with via",
        Close::Beside => {
            "move that thing or an end of the arrow, or give the arrow another way with via"
        }
        Close::Through => "give the arrow another way round with via, or move an end",
        Close::Words => {
            "put more room between the arrow's ends, or move the thing away from the words"
        }
    }
    .to_owned()
}

/// Every closeness the agent answers for: those of its own arrows, and of its arrows with
/// anybody's.
pub(crate) fn crowded_by_agent(things: &[Thing]) -> Vec<Crowded> {
    let mine = |id: &String| things.iter().any(|t| t.id == *id && t.mine);
    crowded(things)
        .into_iter()
        .filter(|c| match c.kind {
            Close::Arrows => mine(&c.ids[0]) || mine(&c.ids[1]),
            _ => mine(&c.ids[0]),
        })
        .collect()
}

/// Every closeness on a board, for arrows of anybody.
pub(crate) fn crowded(things: &[Thing]) -> Vec<Crowded> {
    crowded_with(things, APART)
}

/// As `crowded`, with arrows counted that run closer than `apart`.
pub(crate) fn crowded_with(things: &[Thing], apart: f64) -> Vec<Crowded> {
    let arrows: Vec<&Thing> = things.iter().filter(|t| is_arrow(t)).collect();
    let areas: Vec<&Thing> = things.iter().filter(|t| is_area(t)).collect();
    let solids: Vec<&Thing> = things
        .iter()
        .filter(|t| t.kind.solid() && !is_area(t))
        .collect();
    let mut found = Vec::new();
    let mut add = |kind, a: &Thing, b: &Thing, gap: f64, run: f64| {
        found.push(Crowded {
            kind,
            ids: [a.id.clone(), b.id.clone()],
            names: [a.name.clone(), b.name.clone()],
            gap,
            run,
        });
    };
    for (i, &a) in arrows.iter().enumerate() {
        for &b in arrows.iter().skip(i.saturating_add(1)) {
            if let Some((longest, _, closest)) = side_by_side(&a.path, &b.path, apart)
                && longest >= RUN
            {
                let (x, y) = if a.id <= b.id { (a, b) } else { (b, a) };
                add(Close::Arrows, x, y, closest, longest);
            }
        }
        for &thing in &solids {
            if joined(a, thing, things) || thing.rect.grown(-3.0).crossed(&a.path) {
                continue;
            }
            let near = stretches(&a.path)
                .into_iter()
                .filter_map(|s| near_rect(s, thing.rect, BY_THING))
                .fold((0.0_f64, f64::INFINITY), |(run, gap), (r, g)| {
                    (run + r, gap.min(g))
                });
            // The zone round a thing is a box, so its corners are further than the room kept:
            // the closest the line comes has to be inside it too.
            if near.0 > GRAZE && near.1 < BY_THING {
                add(Close::Beside, a, thing, near.1, near.0);
            }
        }
        for &area in &areas {
            if !theirs(a, area, things)
                && area.rect.grown(-3.0).crossed(&a.path)
                && way_round(&a.path, area.rect)
            {
                add(Close::Through, a, area, 0.0, 0.0);
            }
            // Along its border, as close as the room an arrow keeps from an area.
            if a.ends.iter().flatten().any(|id| *id == area.id) {
                continue;
            }
            let mut run = 0.0_f64;
            let mut gap = f64::INFINITY;
            for edge in sides(area.rect) {
                for s in stretches(&a.path) {
                    if let Some((along, apart)) = beside_each(edge, s)
                        && apart < BY_AREA
                    {
                        run = run.max(along);
                        gap = gap.min(apart);
                    }
                }
            }
            if run >= RUN {
                add(Close::Beside, a, area, gap, run);
            }
        }
        if let Some(label) = a.label {
            let zone = label.rect.grown(AROUND_WORDS);
            for &other in arrows.iter().filter(|o| o.id != a.id) {
                if zone.crossed(&other.path) {
                    add(Close::Words, a, other, 0.0, 0.0);
                }
            }
            for &thing in &solids {
                if zone.shared(thing.rect) > 0.0 {
                    add(Close::Words, a, thing, 0.0, 0.0);
                }
            }
        }
    }
    found
}

/// The counts of a board.
#[cfg(test)]
pub(crate) fn measure(things: &[Thing]) -> Measure {
    let arrows: Vec<&Thing> = things.iter().filter(|t| is_arrow(t)).collect();
    let mut m = Measure {
        arrows: arrows.len(),
        ..Measure::default()
    };
    for (i, a) in arrows.iter().enumerate() {
        for b in arrows.iter().skip(i.saturating_add(1)) {
            if let Some((longest, total, _)) = side_by_side(&a.path, &b.path, APART)
                && longest >= RUN
            {
                m.close_pairs = m.close_pairs.saturating_add(1);
                m.close_px += total;
            }
            if side_by_side(&a.path, &b.path, WISHED).is_some_and(|(longest, ..)| longest >= RUN) {
                m.wish_pairs = m.wish_pairs.saturating_add(1);
            }
        }
        if let Some(label) = a.label
            && !label.rect.grown(4.0).crossed(&a.path)
        {
            m.words_off = m.words_off.saturating_add(1);
        }
    }
    let areas: Vec<&Thing> = things.iter().filter(|t| is_area(t)).collect();
    for &a in &arrows {
        for &area in areas.iter().filter(|area| !theirs(a, area, things)) {
            if area.rect.grown(-3.0).crossed(&a.path) {
                m.through = m.through.saturating_add(1);
                if way_round(&a.path, area.rect) {
                    m.avoidable = m.avoidable.saturating_add(1);
                }
            }
        }
    }
    for c in crowded(things) {
        match c.kind {
            Close::Beside => m.beside = m.beside.saturating_add(1),
            Close::Words => m.near_words = m.near_words.saturating_add(1),
            Close::Arrows | Close::Through => {}
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::super::things::{Heads, ThingKind};
    use super::*;

    fn thing(id: &str, kind: ThingKind, rect: Rect) -> Thing {
        Thing {
            id: id.to_owned(),
            name: id.to_owned(),
            kind,
            rect,
            mine: true,
            text: None,
            path: Vec::new(),
            ends: [None, None],
            hollow: false,
            titled: false,
            inside: Vec::new(),
            label: None,
            diagram: None,
            count: None,
            rows: Vec::new(),
            form: None,
            heads: Heads {
                tail: false,
                head: true,
            },
            about: Vec::new(),
        }
    }

    fn boxed(id: &str, x: f64, y: f64) -> Thing {
        thing(id, ThingKind::Box, Rect::new(x, y, 100.0, 60.0))
    }

    fn arrow(id: &str, from: &str, to: &str, path: &[Point]) -> Thing {
        let mut a = thing(id, ThingKind::Arrow, Rect::around(path).unwrap_or_default());
        a.path = path.to_vec();
        a.ends = [Some(from.to_owned()), Some(to.to_owned())];
        a
    }

    #[test]
    fn two_arrows_16_px_apart_for_200_px_are_crowded_and_32_px_apart_are_not() {
        for (gap, crowded_pair) in [(16.0, true), (23.0, true), (32.0, false)] {
            let board = vec![
                boxed("a", 0.0, 0.0),
                boxed("b", 400.0, 0.0),
                arrow("x", "a", "b", &[(100.0, 20.0), (400.0, 20.0)]),
                arrow("y", "a", "b", &[(100.0, 20.0 + gap), (400.0, 20.0 + gap)]),
            ];
            let found = crowded(&board);
            assert_eq!(
                found.iter().filter(|c| c.kind == Close::Arrows).count(),
                usize::from(crowded_pair),
                "{gap}"
            );
            assert_eq!(measure(&board).close_pairs, usize::from(crowded_pair));
        }
    }

    #[test]
    fn arrows_that_cross_at_a_clear_angle_are_not_crowded() {
        let board = vec![
            boxed("a", 0.0, 0.0),
            boxed("b", 400.0, 400.0),
            boxed("c", 0.0, 400.0),
            boxed("d", 400.0, 0.0),
            arrow("x", "a", "b", &[(100.0, 60.0), (400.0, 400.0)]),
            arrow("y", "c", "d", &[(100.0, 400.0), (400.0, 60.0)]),
        ];
        assert!(crowded(&board).iter().all(|c| c.kind != Close::Arrows));
    }

    #[test]
    fn an_arrow_is_told_by_its_two_ends_and_the_gap_and_length_are_said() {
        let board = vec![
            boxed("a", 0.0, 0.0),
            boxed("b", 400.0, 0.0),
            arrow("x", "a", "b", &[(100.0, 20.0), (400.0, 20.0)]),
            arrow("y", "a", "b", &[(100.0, 30.0), (400.0, 30.0)]),
        ];
        let found = crowded(&board);
        let said: Vec<String> = found.iter().map(|c| describe(c, &board)).collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said.iter().all(|s| s.starts_with(
                "\"a \u{2192} b\" would run 10 px from \"a \u{2192} b\" for 300 px; "
            )),
            "{said:?}"
        );
    }

    #[test]
    fn a_short_stretch_side_by_side_is_not_crowded() {
        let board = vec![
            boxed("a", 0.0, 0.0),
            boxed("b", 400.0, 0.0),
            arrow(
                "x",
                "a",
                "b",
                &[(100.0, 20.0), (130.0, 20.0), (130.0, -80.0)],
            ),
            arrow(
                "y",
                "a",
                "b",
                &[(100.0, 36.0), (130.0, 36.0), (130.0, 150.0)],
            ),
        ];
        assert!(crowded(&board).iter().all(|c| c.kind != Close::Arrows));
    }

    #[test]
    fn an_arrow_beside_a_thing_it_does_not_join_is_close_and_one_far_off_is_not() {
        for (off, close) in [(10.0, true), (23.0, true), (30.0, false)] {
            let board = vec![
                boxed("a", 0.0, 0.0),
                boxed("b", 400.0, 0.0),
                boxed("c", 150.0, 100.0),
                arrow("x", "a", "b", &[(100.0, 30.0), (400.0, 30.0)]),
                // The arrow `y` goes by `c`, `off` above its top side.
                arrow("y", "a", "b", &[(100.0, 100.0 - off), (400.0, 100.0 - off)]),
            ];
            let found = crowded(&board);
            let by = found
                .iter()
                .any(|c| c.kind == Close::Beside && c.ids[0] == "y" && c.ids[1] == "c");
            assert_eq!(by, close, "{off}");
        }
    }

    #[test]
    fn an_arrow_through_an_area_it_has_no_part_in_is_found_when_it_could_go_round() {
        let mut area = thing(
            "area",
            ThingKind::Box,
            Rect::new(150.0, -40.0, 200.0, 140.0),
        );
        area.titled = true;
        area.hollow = true;
        let board = vec![
            boxed("a", 0.0, 0.0),
            boxed("b", 500.0, 0.0),
            area,
            arrow("x", "a", "b", &[(100.0, 30.0), (500.0, 30.0)]),
        ];
        assert!(crowded(&board).iter().any(|c| c.kind == Close::Through));
        let m = measure(&board);
        assert_eq!((m.through, m.avoidable), (1, 1));
    }

    #[test]
    fn an_arrow_into_its_own_area_is_not_through_it() {
        let mut area = thing(
            "area",
            ThingKind::Box,
            Rect::new(150.0, -40.0, 200.0, 140.0),
        );
        area.titled = true;
        area.hollow = true;
        let mut inner = boxed("b", 200.0, 0.0);
        inner.inside = vec!["area".to_owned()];
        let board = vec![
            boxed("a", 0.0, 0.0),
            inner,
            area,
            arrow("x", "a", "b", &[(100.0, 30.0), (200.0, 30.0)]),
        ];
        assert_eq!(measure(&board).through, 0);
    }

    #[test]
    fn words_near_another_arrow_are_found() {
        let mut one = arrow("x", "a", "b", &[(100.0, 30.0), (400.0, 30.0)]);
        one.label = Some(super::super::things::Label {
            rect: Rect::new(210.0, 20.0, 80.0, 20.0),
            size: 20.0,
        });
        let board = vec![
            boxed("a", 0.0, 0.0),
            boxed("b", 400.0, 0.0),
            one,
            arrow("y", "a", "b", &[(100.0, 45.0), (400.0, 45.0)]),
        ];
        assert!(crowded(&board).iter().any(|c| c.kind == Close::Words));
    }
}
