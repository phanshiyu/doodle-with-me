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
use crate::domain::talk::{Place, Reason, Side, Want, Wanted};
use crate::scene::{Cell, Own, Point, Scene, Thing, cells_of, given, loose_excused, own, quoted};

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
    /// For lines too close to something: a change that was tried and clears it, one for each.
    pub(crate) mends: Vec<Mend>,
}

/// One change to a call that takes a fault away, found by trying it on a copy of the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mend {
    /// Move a thing to a cell, with `at`, in the same call.
    Move { target: String, cell: String },
    /// Leave an arrow out of the call: it joins `from` to `to`. With `twin`, another arrow joins
    /// the same two things, so one arrow with both sets of words does.
    Leave {
        from: String,
        to: String,
        twin: bool,
    },
}

impl Mend {
    /// The call with this change made.
    pub(crate) fn apply(&self, wants: &[Want]) -> Vec<Want> {
        match self {
            Self::Move { target, cell } => {
                let same = |a: &str| a.trim().eq_ignore_ascii_case(target.trim());
                let made = wants.iter().position(|want| {
                    matches!(&want.wanted, Wanted::Thing { label, name, .. }
                        if same(name.as_deref().unwrap_or(label)))
                });
                let first_arrow = wants
                    .iter()
                    .position(|want| matches!(want.wanted, Wanted::Link { .. }));
                // Before the arrows, so that they are drawn where the thing will stand and not
                // pulled along after it, unless the thing is only made after them.
                let at = match (first_arrow, made) {
                    (Some(arrow), Some(made)) if made > arrow => wants.len(),
                    (Some(arrow), _) => arrow,
                    (None, _) => wants.len(),
                };
                let moved = Want {
                    wanted: Wanted::Move {
                        target: target.clone(),
                        place: Some(Place {
                            side: Side::At,
                            of: cell.clone(),
                        }),
                        diagram: None,
                    },
                    they_asked: false,
                    on_word: None,
                };
                let mut all = wants.to_vec();
                all.insert(at, moved);
                all
            }
            Self::Leave { from, to, .. } => {
                let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
                let mut left = false;
                wants
                    .iter()
                    .filter(|want| {
                        let is = !left
                            && matches!(&want.wanted, Wanted::Link { from: f, to: t, .. }
                                if same(f, from) && same(t, to));
                        left |= is;
                        !is
                    })
                    .cloned()
                    .collect()
            }
        }
    }

    /// What to tell the agent to do.
    fn said(&self) -> String {
        match self {
            Self::Move { target, cell } => {
                format!(
                    "move {} to {cell} with at, put before the arrow in this call",
                    quoted(target)
                )
            }
            Self::Leave {
                from,
                to,
                twin: false,
            } => format!(
                "leave out the arrow {}",
                quoted(&format!("{from} \u{2192} {to}"))
            ),
            Self::Leave {
                from,
                to,
                twin: true,
            } => format!(
                "draw one arrow for {} with the words of both, and leave the second out",
                quoted(&format!("{from} \u{2192} {to}"))
            ),
        }
    }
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
        if !fault.is_new_in(&had) {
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
        // A line too close to something is the agent's when something it drew outside a plan
        // is in it: what a plan took in, and then shows, was judged when the plan was.
        if fault.is_close()
            && !fault.ids.iter().any(|id| {
                touched.contains(id) && after.iter().any(|t| t.id == *id && t.diagram.is_none())
            })
        {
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

/// What to tell the agent about a line that runs too close: what is wrong, and the one change
/// that was tried and works, or that none was found.
fn closeness(fault: &Own, mend: Option<&Mend>) -> String {
    mend.map_or_else(
        || {
            format!(
                "{}; nothing near it can be moved to clear it, so leave it out, or if you mean it, give a reason",
                fault.what
            )
        },
        |mend| format!("{}; one change that works: {}", fault.what, mend.said()),
    )
}

/// What to tell the agent when its call is refused: each fault with both things, where there is
/// room, and what to change.
fn refusal(found: &[Own], after: &[Thing], notes: &[String], mends: Vec<Option<Mend>>) -> Refused {
    let by = |id: &String| after.iter().find(|t| t.id == *id);
    let mut lines: Vec<String> = Vec::new();
    let mut rooms: Vec<(String, String)> = Vec::new();
    for (n, fault) in found.iter().take(MOST_NAMED).enumerate() {
        let line = match (fault.rule, fault.ids.as_slice()) {
            (_, [_, _]) if fault.is_close() => {
                closeness(fault, mends.get(n).and_then(Option::as_ref))
            }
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
        mends: mends.into_iter().flatten().collect(),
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
            .filter(|f| f.is_new_in(&had))
            .filter(|f| f.excusable() && f.ids.iter().any(|id| touched.contains(id)))
            .flat_map(|f| f.ids)
            .filter(|id| touched.contains(id))
            .filter(|id| {
                things
                    .iter()
                    .any(|t| t.id == *id && t.kind.joins() && t.mine)
            })
            .collect();
        // The one drawn first is put right first, whatever the shapes are called: a call sent
        // again gets new names, and has to come out as it was told it would.
        let mut bad = bad;
        bad.sort_by_key(|id| things.iter().position(|t| t.id == *id));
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
            .filter(|f| f.is_new_in(had))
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

/// What a call is to do, as it was asked.
struct Call<'a> {
    sentence: u64,
    text: &'a str,
    wants: &'a [Want],
    reasons: &'a [Reason],
}

/// What trying a call on a copy of the board came to.
struct Tried {
    scene: Scene,
    book: Book,
    planned: Vec<Planned>,
    notes: Vec<String>,
    after: Vec<Thing>,
    touched: BTreeSet<String>,
    verdict: Verdict,
}

/// Tries a call on copies of the board and the book, and judges it.
fn run(
    (scene, book): (&Scene, &Book),
    call: &Call<'_>,
    wants: &[Want],
    next_shape: impl FnMut() -> String,
) -> Tried {
    let before = scene.things();
    let marks: Vec<(String, Mark)> = scene
        .items()
        .iter()
        .map(|item| (item.mark.shape.clone(), item.mark.clone()))
        .collect();
    let mut trial = scene.clone();
    let mut trial_book = book.clone();
    let (planned, notes) = place(
        &mut trial,
        &mut trial_book,
        call.sentence,
        call.text,
        wants,
        next_shape,
    );
    let touched = changed(&marks, &trial);
    reroute(&mut trial, &touched, &before);
    let after = trial.things();
    let verdict = judge(
        (scene, &trial_book),
        &before,
        &after,
        &touched,
        call.reasons,
    );
    Tried {
        scene: trial,
        book: trial_book,
        planned,
        notes,
        after,
        touched,
        verdict,
    }
}

/// How many changes are tried for each fault before it is left to a reason.
const MOST_TRIES: usize = 24;

/// A fault by what it is about, which stays the same from one try to the next: the things of a
/// pair come in the order of their ids, and a try gives new things new ids.
fn by_names(fault: &Own) -> (&'static str, Vec<&String>) {
    let mut names: Vec<&String> = fault.names.iter().collect();
    names.sort();
    (fault.rule, names)
}

/// Whether `mend` takes `fault` away without adding a refusal of its own.
fn clears(
    board: (&Scene, &Book),
    call: &Call<'_>,
    mend: &Mend,
    (fault, all): (&Own, &[Own]),
) -> bool {
    let mut n = 0_u32;
    let tried = run(board, call, &mend.apply(call.wants), || {
        n = n.saturating_add(1);
        format!("m{n}")
    });
    let left = &tried.verdict.refused;
    left.iter()
        .all(|f| all.iter().any(|a| by_names(a) == by_names(f)))
        && !left.iter().any(|f| by_names(f) == by_names(fault))
}

/// The free cells next to `thing`, near ones first. A thing sent to a cell that is taken goes
/// somewhere else, so a taken one is not told.
fn neighbours(thing: &Thing, all: &[Thing]) -> Vec<String> {
    let at = Cell::of(thing.rect.centre());
    let mut found = Vec::new();
    for reach in 1..=2_i32 {
        for (dc, dr) in [(0_i32, 1_i32), (1, 0), (0, -1), (-1, 0)] {
            let cell = Cell {
                column: at.column.saturating_add(dc.saturating_mul(reach)),
                row: at.row.saturating_add(dr.saturating_mul(reach)),
            };
            let taken = all
                .iter()
                .any(|t| t.id != thing.id && t.kind.solid() && t.rect.shared(cell.rect()) > 0.0);
            if !taken {
                found.push(cell.name());
            }
        }
    }
    found
}

/// One change that clears a line that is too close, tried on a copy of the board: moving the
/// thing it is close to, or an end of the arrow, one cell or two; else leaving out the arrow the
/// call drew.
fn mend_for(
    board: (&Scene, &Book),
    call: &Call<'_>,
    tried: &Tried,
    (fault, all): (&Own, &[Own]),
) -> Option<Mend> {
    let by = |id: &String| tried.after.iter().find(|t| t.id == *id);
    let [x, y] = fault.ids.as_slice() else {
        return None;
    };
    let (a, b) = (by(x)?, by(y)?);
    // The arrow to change: the one that is new; if both are, the later.
    let position = |t: &Thing| tried.after.iter().position(|o| o.id == t.id);
    let arrow = match (a.kind.joins() && a.mine, b.kind.joins() && b.mine) {
        (true, true) => {
            let new = |t: &Thing| tried.touched.contains(&t.id);
            match (new(a), new(b)) {
                (true, false) => a,
                (false, true) => b,
                _ => {
                    if position(a) >= position(b) {
                        a
                    } else {
                        b
                    }
                }
            }
        }
        (true, false) => a,
        (false, true) => b,
        (false, false) => return None,
    };
    let other = if arrow.id == a.id { b } else { a };
    let mut movable: Vec<&Thing> = Vec::new();
    let ends: Vec<&Thing> = arrow.ends.iter().flatten().filter_map(&by).collect();
    for thing in std::iter::once(other).chain(ends) {
        let free = thing.mine
            && !thing.kind.joins()
            && thing.diagram.is_none()
            && !board.0.is_placed(&thing.id)
            && !movable.iter().any(|m| m.id == thing.id);
        if free {
            movable.push(thing);
        }
    }
    // What the call made goes before what was there.
    movable.sort_by_key(|t| !tried.touched.contains(&t.id));
    let mut trials = 0_usize;
    for thing in movable {
        for cell in neighbours(thing, &tried.after) {
            trials = trials.saturating_add(1);
            if trials > MOST_TRIES {
                break;
            }
            let mend = Mend::Move {
                target: thing.name.clone(),
                cell,
            };
            if clears(board, call, &mend, (fault, all)) {
                return Some(mend);
            }
        }
    }
    let name = |end: &Option<String>| end.as_ref().and_then(by).map(|t| t.name.clone());
    let (from, to) = (name(&arrow.ends[0])?, name(&arrow.ends[1])?);
    let twin = tried.after.iter().any(|t| {
        t.id != arrow.id && t.kind.joins() && {
            let ends = (name(&t.ends[0]), name(&t.ends[1]));
            ends == (Some(from.clone()), Some(to.clone()))
                || ends == (Some(to.clone()), Some(from.clone()))
        }
    });
    let mend = Mend::Leave { from, to, twin };
    clears(board, call, &mend, (fault, all)).then_some(mend)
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
    let call = Call {
        sentence,
        text,
        wants,
        reasons,
    };
    let mut tried = run((scene, book), &call, wants, next_shape);
    if !tried.verdict.refused.is_empty() {
        let refused = &tried.verdict.refused;
        // A change is looked for only for the faults that will be named.
        let mends: Vec<Option<Mend>> = refused
            .iter()
            .take(MOST_NAMED)
            .map(|fault| {
                fault
                    .is_close()
                    .then(|| mend_for((scene, book), &call, &tried, (fault, refused)))
                    .flatten()
            })
            .collect();
        return Err(refusal(refused, &tried.after, &tried.verdict.notes, mends));
    }
    for (x, y, why) in &tried.verdict.keep {
        if let (Some(a), Some(b)) = (
            tried.after.iter().find(|t| t.id == *x),
            tried.after.iter().find(|t| t.id == *y),
        ) {
            tried.scene.allow(a, b, why);
        }
    }
    if tried.verdict.let_through > 0 {
        tried.notes.push(format!(
            "{} left as you said, on purpose",
            tried.verdict.let_through
        ));
    }
    tried.notes.extend(tried.verdict.notes);
    *scene = tried.scene;
    *book = tried.book;
    Ok((tried.planned, tried.notes))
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
