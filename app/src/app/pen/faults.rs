//! The faults the agent answers for in its own drawing, and the one way past them: a reason it
//! writes. A call that would add a fault is put right if that can be done, else refused, and
//! nothing of it reaches the board or the book.
//!
//! What the person did is never a fault here. A call is judged by what it adds: a fault that was
//! on the board before it, or that touches nothing the call changed, is not its own.

use std::collections::BTreeSet;

use crate::app::layout::Book;
use crate::app::layout::route;
use crate::domain::page::Mark;
use crate::domain::talk::{Reason, Side, Want};
use crate::scene::{Own, Point, Scene, Thing, cells_of, given, loose_excused, own, quoted};

use super::{Planned, along, blockers, end, place, spots, world};

/// The most faults one refusal names.
const MOST_NAMED: usize = 3;

/// What a call was refused for, for the agent and for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) why: String,
    /// How many faults of each rule, for counting them.
    pub(crate) rules: Vec<(&'static str, usize)>,
    /// The pairs of things at fault, by name.
    pub(crate) pairs: Vec<[String; 2]>,
    /// For things that lie on others: the thing, and a cell where there is room.
    pub(crate) rooms: Vec<(String, String)>,
}

/// The ids of what a call added or changed: new things, and things now somewhere else, another
/// size, with other words or another way.
pub(super) fn changed(before: &[(String, Mark)], scene: &Scene) -> BTreeSet<String> {
    scene
        .items()
        .iter()
        .filter(|item| {
            before
                .iter()
                .find(|(shape, _)| *shape == item.mark.shape)
                .is_none_or(|(_, was)| was != &item.mark)
        })
        .map(|item| item.mark.shape.clone())
        .collect()
}

/// What judging a call found.
#[derive(Debug, Default)]
struct Verdict {
    /// What it adds that nothing excuses.
    refused: Vec<Own>,
    /// What to tell the agent about its reasons.
    notes: Vec<String>,
    /// The pairs whose reasons are kept, by id.
    keep: Vec<(String, String, String)>,
    /// How many reasons let a fault through.
    let_through: usize,
}

fn judge(
    (scene, book): (&Scene, &Book),
    before: &[Thing],
    after: &[Thing],
    touched: &BTreeSet<String>,
    reasons: &[Reason],
) -> Verdict {
    let mut verdict = Verdict::default();
    let had = own(before);
    let now = own(after);
    let reading = given(after, reasons);
    let given = reading.pairs;
    verdict.notes = reading.notes;
    for (x, y, why) in &given {
        let any = now.iter().any(|f| f.is_pair(x, y));
        if any {
            verdict.keep.push((x.clone(), y.clone(), why.clone()));
        } else {
            let (a, b) = (
                after
                    .iter()
                    .find(|t| t.id == *x)
                    .map_or("", |t| t.name.as_str()),
                after
                    .iter()
                    .find(|t| t.id == *y)
                    .map_or("", |t| t.name.as_str()),
            );
            verdict.notes.push(format!(
                "the reason for {} and {} was ignored: nothing lies on anything there",
                quoted(a),
                quoted(b)
            ));
        }
    }
    for fault in now {
        if had.iter().any(|old| old.key() == fault.key()) {
            continue;
        }
        // Only what the call touched is its own.
        if !fault.ids.iter().any(|id| touched.contains(id)) {
            continue;
        }
        // A thing the person put where it is may grow over what lies near: its place is theirs.
        if fault.rule == "overlap" && fault.ids.iter().any(|id| scene.is_placed(id)) {
            continue;
        }
        // The same for any fault that comes from where they put a thing: an edit of what is on it
        // goes through. A new thing or arrow of the agent's laid on it is not that, so it is
        // still refused.
        let touched_here = || fault.ids.iter().filter(|id| touched.contains(*id));
        if fault.ids.iter().any(|id| scene.is_placed(id))
            && touched_here().all(|id| scene.is_placed(id))
        {
            continue;
        }
        // Two arrows of one plan that cross: the plan took that in and said so, because some
        // graphs can't be drawn without, so showing them in their places is not refused for it.
        if fault.rule == "crossing" && of_one_plan(&fault, after) {
            continue;
        }
        let excused = if fault.rule == "loose_end" {
            loose_excused(&fault, after, &given)
        } else {
            fault.excusable()
                && fault.pair().is_some_and(|(x, y)| {
                    given
                        .iter()
                        .any(|(gx, gy, _)| (gx.as_str(), gy.as_str()) == (x, y))
                        || scene.allowed(after, x, y).is_some()
                        || book.excused(x, y)
                })
        };
        if excused {
            verdict.let_through = verdict.let_through.saturating_add(1);
        } else {
            verdict.refused.push(fault);
        }
    }
    verdict
}

/// Whether both things of a fault are parts of the same diagram.
fn of_one_plan(fault: &Own, after: &[Thing]) -> bool {
    let plan = |id: &String| {
        after
            .iter()
            .find(|t| t.id == *id)
            .and_then(|t| t.diagram.as_deref())
    };
    match fault.ids.as_slice() {
        [a, b] => plan(a).is_some() && plan(a) == plan(b),
        _ => false,
    }
}

/// What to tell the agent when its call is refused: each fault with both things, where there is
/// room, and what to change.
fn refusal(found: &[Own], after: &[Thing], notes: &[String]) -> Refused {
    let by = |id: &String| after.iter().find(|t| t.id == *id);
    let mut lines: Vec<String> = Vec::new();
    let mut rooms: Vec<(String, String)> = Vec::new();
    for fault in found.iter().take(MOST_NAMED) {
        let line = match (fault.rule, fault.ids.as_slice()) {
            ("overlap", [x, y]) => {
                // The one drawn later is the one to move.
                let (top, under) = match (by(x), by(y)) {
                    (Some(a), Some(b))
                        if a.mine && (!b.mine || fault.names.first() == Some(&a.name)) =>
                    {
                        (a, b)
                    }
                    (Some(a), Some(b)) => (b, a),
                    _ => continue,
                };
                let spot = spots::beside(
                    (top.rect.width, top.rect.height),
                    Side::Below,
                    under.rect,
                    spots::GAP_X,
                    &world(after, std::slice::from_ref(&top.id)),
                );
                rooms.push((top.name.clone(), cells_of(spot).name()));
                format!(
                    "{}; there is room at {}: move {} there with at, or give a reason",
                    fault.what,
                    cells_of(spot).name(),
                    quoted(&top.name)
                )
            }
            ("through", [_, _]) => format!(
                "{}; move that thing out of the way, or give the arrow cells to go through with via",
                fault.what
            ),
            ("words", [_, _]) => format!(
                "{}; move that thing further from the arrow, or put more room between the arrow's ends",
                fault.what
            ),
            ("loose_end", [_]) => format!(
                "{}; draw it again between two things that are on the board. Only if an end must \
                 be free (traffic from outside, the axis of a graph), add on_purpose with the \
                 arrow and the thing at its other end, and a sentence that says which end is \
                 free (the start or the end) and why",
                fault.what
            ),
            ("person", [_, _]) => format!(
                "{}; draw an arrow from the person who is there instead (in a plan, say it in \
                 its text), or give a reason if they really are two people",
                fault.what
            ),
            _ => format!(
                "{}; give one of them another way with via, or move one end",
                fault.what
            ),
        };
        lines.push(line);
    }
    let more = found.len().saturating_sub(MOST_NAMED);
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    let mut why = format!("refused: {}.", lines.join(". "));
    for note in notes {
        why.push(' ');
        why.push_str(note);
        why.push('.');
    }
    why.push_str(
        " Nothing was said or drawn. Send it again changed. If two things must lie on each other, \
         add on_purpose with both names and a sentence saying why.",
    );
    let mut rules: Vec<(&'static str, usize)> = Vec::new();
    for fault in found {
        match rules.iter_mut().find(|(rule, _)| *rule == fault.rule) {
            Some((_, count)) => *count = count.saturating_add(1),
            None => rules.push((fault.rule, 1)),
        }
    }
    let pairs = found
        .iter()
        .filter_map(|f| match f.names.as_slice() {
            [a, b] => Some([a.clone(), b.clone()]),
            _ => None,
        })
        .collect();
    Refused {
        why,
        rules,
        pairs,
        rooms,
    }
}

/// Another way for each new arrow that has a new fault, tried before anyone is told: the other
/// side of its ends, round above, below, left or right.
fn reroute(scene: &mut Scene, touched: &BTreeSet<String>, before: &[Thing]) {
    let had = own(before);
    for _ in 0..8 {
        let things = scene.things();
        let bad: Vec<String> = own(&things)
            .into_iter()
            .filter(|f| !had.iter().any(|old| old.key() == f.key()))
            .filter(|f| f.excusable() && f.ids.iter().any(|id| touched.contains(id)))
            .flat_map(|f| f.ids)
            .filter(|id| touched.contains(id))
            .filter(|id| {
                things
                    .iter()
                    .any(|t| t.id == *id && t.kind.joins() && t.mine)
            })
            .collect();
        let Some(arrow) = bad.first() else { break };
        if !try_ways(scene, arrow, &had) {
            break;
        }
    }
}

/// Gives one arrow the first other way that leaves it without a new fault. Says whether it did.
fn try_ways(scene: &mut Scene, arrow: &str, had: &[Own]) -> bool {
    let things = scene.things();
    let Some(item) = scene.item(arrow).cloned() else {
        return false;
    };
    let ends = (
        item.mark
            .from
            .as_ref()
            .and_then(|id| things.iter().find(|t| t.id == *id)),
        item.mark
            .to
            .as_ref()
            .and_then(|id| things.iter().find(|t| t.id == *id)),
    );
    let (Some(a), Some(b)) = ends else {
        return false;
    };
    let solid = blockers(&things, a, b);
    let (ca, cb) = (a.rect.centre(), b.rect.centre());
    let middle = (f64::midpoint(ca.0, cb.0), f64::midpoint(ca.1, cb.1));
    let reach = (ca.0 - cb.0).abs().max((ca.1 - cb.1).abs()) / 2.0 + 120.0;
    let mut ways: Vec<Vec<Point>> = vec![
        route::route(end(a), end(b), &solid, true),
        route::via(end(a), end(b), &[(middle.0, middle.1 - reach)]),
        route::via(end(a), end(b), &[(middle.0, middle.1 + reach)]),
        route::via(end(a), end(b), &[(middle.0 - reach, middle.1)]),
        route::via(end(a), end(b), &[(middle.0 + reach, middle.1)]),
    ];
    ways.retain(|way| way.len() >= 2);
    let count = |scene: &Scene| {
        own(&scene.things())
            .into_iter()
            .filter(|f| f.ids.iter().any(|id| id == arrow))
            .filter(|f| !had.iter().any(|old| old.key() == f.key()))
            .count()
    };
    let now = count(scene);
    let mut best: Option<(usize, Mark)> = None;
    for way in ways {
        let mark = along(item.mark.clone(), &way);
        let mut trial = scene.clone();
        trial.replan(mark.clone());
        let faults = count(&trial);
        if faults < now && best.as_ref().is_none_or(|(least, _)| faults < *least) {
            best = Some((faults, mark));
            if faults == 0 {
                break;
            }
        }
    }
    match best {
        Some((_, mark)) => {
            scene.replan(mark);
            true
        }
        None => false,
    }
}

/// What a call did, or why not. Works on a copy: when the call is refused, `scene` and `book` are
/// exactly as they were.
///
/// # Errors
///
/// When the call would add a fault of the agent's own that no reason excuses.
pub(crate) fn attempt(
    scene: &mut Scene,
    book: &mut Book,
    sentence: u64,
    text: &str,
    wants: &[Want],
    reasons: &[Reason],
    next_shape: impl FnMut() -> String,
) -> Result<(Vec<Planned>, Vec<String>), Refused> {
    let before = scene.things();
    let marks: Vec<(String, Mark)> = scene
        .items()
        .iter()
        .map(|item| (item.mark.shape.clone(), item.mark.clone()))
        .collect();
    let mut trial = scene.clone();
    let mut trial_book = book.clone();
    let (planned, mut notes) = place(
        &mut trial,
        &mut trial_book,
        sentence,
        text,
        wants,
        next_shape,
    );
    let touched = changed(&marks, &trial);
    reroute(&mut trial, &touched, &before);
    let after = trial.things();
    let verdict = judge((scene, &trial_book), &before, &after, &touched, reasons);
    if !verdict.refused.is_empty() {
        return Err(refusal(&verdict.refused, &after, &verdict.notes));
    }
    for (x, y, why) in &verdict.keep {
        if let (Some(a), Some(b)) = (
            after.iter().find(|t| t.id == *x),
            after.iter().find(|t| t.id == *y),
        ) {
            trial.allow(a, b, why);
        }
    }
    if verdict.let_through > 0 {
        notes.push(format!(
            "{} left as you said, on purpose",
            verdict.let_through
        ));
    }
    notes.extend(verdict.notes);
    *scene = trial;
    *book = trial_book;
    Ok((planned, notes))
}

/// What a call would be refused for, with the board left alone.
///
/// # Errors
///
/// As `attempt`.
pub(crate) fn check_call(
    scene: &Scene,
    book: &Book,
    text: &str,
    wants: &[Want],
    reasons: &[Reason],
    mut shapes: u64,
) -> Result<(), Refused> {
    let (mut trial, mut trial_book) = (scene.clone(), book.clone());
    attempt(&mut trial, &mut trial_book, 0, text, wants, reasons, || {
        shapes = shapes.saturating_add(1);
        format!("s{shapes}")
    })
    .map(|_| ())
}
