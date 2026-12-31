//! The plan must add no fault of the agent's own. It is laid out afresh when keeping what is on
//! the board gives one, and if that is not enough the whole diagram goes to free space. What the
//! person moved never moves. What is left is refused, unless the agent wrote a reason.

use std::collections::BTreeMap;

use crate::domain::talk::Reason;
use crate::scene::{Rect, Scene, cells_of};

use super::{
    Body, Book, CELL, Diagram, Doc, Piece, Status, Was, again, clear, nodes, pixel, shift,
};

/// What is known of the plan being taken in.
pub(super) struct Case<'a> {
    pub(super) book: &'a Book,
    pub(super) scene: &'a Scene,
    pub(super) old: Option<&'a Diagram>,
    pub(super) doc: &'a Doc,
    pub(super) name: &'a str,
    pub(super) reasons: &'a [Reason],
    pub(super) was: &'a Was,
}

/// A layout: where the parts go, whether it was laid out afresh, and what is held in place.
pub(super) struct Laid {
    pub(super) pieces: Vec<Piece>,
    pub(super) fresh: bool,
    pub(super) pins: BTreeMap<String, Rect>,
}

/// What the gate lets through.
pub(super) struct Gated {
    pub(super) laid: Laid,
    pub(super) excused: Vec<clear::Kept>,
    /// What to tell the agent about reasons.
    pub(super) told: Vec<String>,
}

/// What a diagram laid out afresh keeps: what the person moved, and what was put in cells.
pub(super) fn held(old: &Diagram, scene: &Scene, was: &Was, doc: Option<&Doc>) -> Was {
    let mut held = Was {
        rects: BTreeMap::new(),
        theirs: was.theirs.clone(),
        // What the agent placed by hand goes when the plan is laid out afresh, unless asked to keep it.
        pins: doc.map_or_else(
            || was.pins.clone(),
            |doc| nodes::fixed(doc).into_iter().collect(),
        ),
        rows: BTreeMap::new(),
        ways: BTreeMap::new(),
        set_out: was.set_out.clone(),
    };
    held.pins.extend(
        was.rects
            .iter()
            .filter(|(key, _)| old.status(key, scene) == Status::Theirs)
            .map(|(key, rect)| (key.clone(), *rect)),
    );
    held
}

/// How far, in whole cells, the nearest place is where a diagram of this room has an empty cell
/// round it.
fn free_offset(room: Rect, taken: &[Rect]) -> Option<(f64, f64)> {
    let clear = |dx: f64, dy: f64| {
        let spot =
            Rect::new(room.x + dx, room.y + dy, room.width, room.height).grown(CELL.0.min(CELL.1));
        !taken.iter().any(|t| t.shared(spot) > 0.0)
    };
    (1..=8_i32).find_map(|ring| {
        let (rx, ry) = (f64::from(ring) * CELL.0, f64::from(ring) * CELL.1);
        [
            (rx, 0.0),
            (0.0, ry),
            (-rx, 0.0),
            (0.0, -ry),
            (rx, ry),
            (-rx, ry),
            (rx, -ry),
            (-rx, -ry),
        ]
        .into_iter()
        .find(|&(dx, dy)| clear(dx, dy))
    })
}

/// The diagram's parts moved to the nearest free place that suits `fits`, if there is one.
fn away(pieces: &[Piece], taken: &[Rect], fits: impl Fn(&[Piece]) -> bool) -> Option<Vec<Piece>> {
    let room = pieces.iter().map(Piece::extent).reduce(Rect::union)?;
    let mut tried = Vec::new();
    for ring in 1..=8_i32 {
        let (rx, ry) = (f64::from(ring) * CELL.0, f64::from(ring) * CELL.1);
        for (dx, dy) in [
            (rx, 0.0),
            (0.0, ry),
            (-rx, 0.0),
            (0.0, -ry),
            (rx, ry),
            (-rx, ry),
            (rx, -ry),
            (-rx, -ry),
        ] {
            let spot = Rect::new(room.x + dx, room.y + dy, room.width, room.height)
                .grown(CELL.0.min(CELL.1));
            if taken.iter().any(|t| t.shared(spot) > 0.0) {
                continue;
            }
            let mut moved = pieces.to_vec();
            shift(&mut moved, dx, dy);
            if fits(&moved) {
                tried.push(moved);
                return tried.pop();
            }
        }
    }
    None
}

/// What the person moved stays where they put it, in the plan too.
fn keep_theirs(old: Option<&Diagram>, scene: &Scene, pieces: &mut [Piece]) {
    let Some(old) = old else { return };
    for piece in pieces {
        let moved = matches!(old.status(&piece.key, scene), Status::Theirs);
        if moved && let Some(at) = old.place(&piece.key, scene) {
            let new = piece.rect();
            if piece.ends.is_none() {
                piece.mark = piece.mark.shifted(pixel(at.x - new.x), pixel(at.y - new.y));
            }
        }
    }
}

/// The layout, or why the plan is not taken.
pub(super) fn gate(case: &Case<'_>, mut laid: Laid) -> Result<Gated, String> {
    let Case {
        book,
        scene,
        old,
        doc,
        name,
        reasons,
        was,
    } = *case;
    keep_theirs(old, scene, &mut laid.pieces);
    let shown: Vec<String> = old.map_or_else(Vec::new, |d| {
        d.shapes()
            .into_iter()
            .chain(d.joined().iter().cloned())
            .collect()
    });
    let others = clear::others(scene, name, &shown);
    let graph = matches!(doc.body, Body::Flow(_) | Body::State(_) | Body::Tables(_));
    let before = old
        .map(|d| clear::faults(&d.pieces, &others, graph))
        .unwrap_or_default();
    let mut all = clear::faults(&laid.pieces, &others, graph);
    let mut found = clear::added(all.clone(), &before);
    let fixed_by_plan: BTreeMap<String, Rect> = nodes::fixed(doc).into_iter().collect();
    if !found.is_empty()
        && let Some(old) = old
    {
        // Only what the person moved and what the plan itself fixes stays where it is.
        let mut candidate = again(old, doc, &held(old, scene, was, Some(doc)));
        keep_theirs(Some(old), scene, &mut candidate);
        let now = clear::faults(&candidate, &others, graph);
        let added = clear::added(now.clone(), &before);
        if added.len() < found.len() {
            laid = Laid {
                pieces: candidate,
                fresh: true,
                pins: fixed_by_plan.clone(),
            };
            (all, found) = (now, added);
        }
    }
    let fixed = !fixed_by_plan.is_empty()
        || old.is_some_and(|d| {
            d.pieces
                .iter()
                .any(|p| d.status(&p.key, scene) == Status::Theirs)
        });
    let taken = book.taken(scene, name);
    if !found.is_empty()
        && !fixed
        && let Some(moved) = away(&laid.pieces, &taken, |candidate| {
            clear::added(clear::faults(candidate, &others, graph), &before).is_empty()
        })
    {
        laid = Laid {
            pieces: moved,
            fresh: true,
            pins: fixed_by_plan,
        };
        all = clear::faults(&laid.pieces, &others, graph);
        found = clear::added(all.clone(), &before);
    }
    let (rest, excused, told) = clear::excuse(
        (found, &all),
        &laid.pieces,
        &others,
        reasons,
        old.map_or(&[], |d| d.excused.as_slice()),
    );
    if !rest.is_empty() {
        let room = laid.pieces.iter().map(Piece::extent).reduce(Rect::union);
        let at = room.and_then(|room| {
            let (dx, dy) = free_offset(room, &taken)?;
            Some(cells_of(Rect::new(room.x + dx, room.y + dy, room.width, room.height)).name())
        });
        return Err(clear::refusal(&rest, &told, at));
    }
    Ok(Gated {
        laid,
        excused,
        told,
    })
}
