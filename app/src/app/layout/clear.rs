//! Whether a planned diagram keeps clear of the faults the agent answers for, next to the rest of
//! the board, and the reasons it may have for the ones it can't.

use crate::domain::page::Mark;
use crate::domain::talk::Reason;
use crate::scene::{Own, Scene, Thing, given, own, quoted};

use super::{Piece, sketch};

/// A reason the agent gave for two parts of a plan, kept with how both were drawn: once either is
/// moved, resized or redrawn, it no longer holds.
#[derive(Debug, Clone)]
pub(super) struct Kept {
    keys: [String; 2],
    marks: [Mark; 2],
    why: String,
}

/// The board but for the diagram called `name` and the shapes that show it: what the plan has to
/// keep clear of.
pub(super) fn others(scene: &Scene, name: &str, shown: &[String]) -> Vec<Thing> {
    scene
        .things()
        .into_iter()
        .filter(|t| t.diagram.as_deref() != Some(name) && !shown.contains(&t.id))
        .collect()
}

/// The faults of a plan's parts against each other and against the rest of the board. Arrows that
/// cross are left out: some graphs cannot be drawn without, and they are told, not refused. So are
/// lines of the plan that run too close to each other or to a part of it: the layout keeps room
/// where it can and is scored on it, but the agent has no way to mend what it cannot, short of
/// leaving a line out. Against the rest of the board they count.
pub(super) fn faults(pieces: &[Piece], others: &[Thing], graph: bool) -> Vec<Own> {
    let mut things = sketch(pieces).things();
    let inner = things.len();
    things.extend(others.iter().cloned());
    own(&things)
        .into_iter()
        .filter(|fault| fault.rule != "crossing")
        .filter(|fault| {
            !fault.is_close()
                || fault
                    .ids
                    .iter()
                    .any(|id| things.iter().skip(inner).any(|t| t.id == *id))
        })
        // The frames and lanes of a sequence or a chart are laid out by the template: only what
        // they do to the rest of the board is held against them.
        .filter(|fault| {
            graph
                || fault
                    .ids
                    .iter()
                    .any(|id| things.iter().skip(inner).any(|t| t.id == *id))
        })
        .collect()
}

/// The faults of `now` that `before` didn't have.
pub(super) fn added(now: Vec<Own>, before: &[Own]) -> Vec<Own> {
    now.into_iter()
        .filter(|fault| fault.is_new_in(before))
        .collect()
}

fn mark_of<'a>(pieces: &'a [Piece], key: &str) -> Option<&'a Mark> {
    pieces.iter().find(|p| p.key == key).map(|p| &p.mark)
}

/// What is left of `found` once the reasons are heard, the reasons that hold now, and what to tell
/// the agent about them.
pub(super) fn excuse(
    (found, all): (Vec<Own>, &[Own]),
    pieces: &[Piece],
    others: &[Thing],
    reasons: &[Reason],
    old: &[Kept],
) -> (Vec<Own>, Vec<Kept>, Vec<String>) {
    let mut things = sketch(pieces).things();
    things.extend(others.iter().cloned());
    let reading = given(&things, reasons);
    let mut kept: Vec<Kept> = old
        .iter()
        .filter(|k| {
            k.keys
                .iter()
                .zip(&k.marks)
                .all(|(key, mark)| mark_of(pieces, key) == Some(mark))
        })
        .cloned()
        .collect();
    let mut notes = reading.notes;
    for (x, y, why) in &reading.pairs {
        let both = (mark_of(pieces, x), mark_of(pieces, y));
        if let (Some(a), Some(b)) = both {
            if all.iter().any(|f| f.is_pair(x, y)) {
                kept.retain(|k| k.keys != [x.clone(), y.clone()]);
                kept.push(Kept {
                    keys: [x.clone(), y.clone()],
                    marks: [a.clone(), b.clone()],
                    why: why.clone(),
                });
            } else {
                let name = |key: &String| {
                    things
                        .iter()
                        .find(|t| t.id == *key)
                        .map_or_else(String::new, |t| quoted(&t.name))
                };
                notes.push(format!(
                    "the reason for {} and {} was ignored: nothing lies on anything there",
                    name(x),
                    name(y),
                ));
            }
        } else {
            notes.push(
                "a reason was ignored: it names a thing of the person's, not a part of this plan"
                    .to_owned(),
            );
        }
    }
    let rest = found
        .into_iter()
        .filter(|fault| {
            !(fault.excusable()
                && fault.ids.len() == 2
                && kept
                    .iter()
                    .any(|k| fault.is_pair(&k.keys[0], &k.keys[1]) && !k.why.is_empty()))
        })
        .collect();
    (rest, kept, notes)
}

/// What to tell the agent when a plan is not taken.
pub(super) fn refusal(found: &[Own], notes: &[String], room: Option<String>) -> String {
    let said: Vec<&str> = found
        .iter()
        .take(3)
        .map(|fault| fault.what.as_str())
        .collect();
    let more = found.len().saturating_sub(3);
    let mut parts = vec![if more > 0 {
        format!("refused: {}; and {more} more.", said.join("; "))
    } else {
        format!("refused: {}.", said.join("; "))
    }];
    parts.extend(notes.iter().map(|note| format!("{note}.")));
    if let Some(cells) = room {
        parts.push(format!(
            "There is room for the whole diagram at {cells}: send it again with at set to that cell."
        ));
    }
    parts.push(
        "The plan was not taken, and the board is as it was. If two parts must lie on each other, \
         add on_purpose with both names and a sentence saying why."
            .to_owned(),
    );
    parts.join(" ")
}

impl Kept {
    /// Whether this reason is for these two parts, and both are still as they were drawn.
    pub(super) fn holds_for(&self, pieces: &[Piece], x: &str, y: &str) -> bool {
        let pair = if x <= y { [x, y] } else { [y, x] };
        self.keys.iter().zip(pair).all(|(key, want)| key == want)
            && self
                .keys
                .iter()
                .zip(&self.marks)
                .all(|(key, mark)| mark_of(pieces, key) == Some(mark))
    }
}
