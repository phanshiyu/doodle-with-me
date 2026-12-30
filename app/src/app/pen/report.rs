//! What a sentence did to the board, told in the reply to it, so that the agent needn't look.

use crate::domain::talk::{Want, Wanted};
use crate::scene::{Fault, Scene, Thing, ThingKind, cells_of};

/// The most faults one reply tells.
const MOST_FAULTS: usize = 3;
/// The most things one reply names as moved without being asked.
const MOST_MOVED: usize = 6;
/// Less than this is no move.
const STILL: f64 = 0.5;

/// The board as it was before a sentence.
pub(crate) struct Before {
    things: Vec<Thing>,
    faults: Vec<Fault>,
}

/// A fault is the same one while it is the same rule about the same things.
fn key(fault: &Fault) -> (&'static str, Vec<&str>) {
    let mut ids: Vec<&str> = fault.ids.iter().map(String::as_str).collect();
    ids.sort_unstable();
    (fault.problem.rule, ids)
}

/// The names a sentence asked to have something done to.
fn targets(wants: &[Want]) -> Vec<&str> {
    wants
        .iter()
        .flat_map(|want| match &want.wanted {
            Wanted::Move { target, .. }
            | Wanted::Line { target, .. }
            | Wanted::Count { target, .. }
            | Wanted::Recolour { target, .. }
            | Wanted::Reword { target, .. }
            | Wanted::Erase { target }
            | Wanted::Show { target, .. } => std::slice::from_ref(target),
            Wanted::Tidy { targets } => targets.as_slice(),
            _ => &[],
        })
        .map(|target| target.trim())
        .collect()
}

fn placed(thing: &Thing) -> String {
    let name = thing.name.replace('"', "'");
    format!("\"{name}\" {}", cells_of(thing.rect).name())
}

impl Before {
    pub(crate) fn of(scene: &Scene) -> Self {
        let things = scene.things();
        let faults = scene.faults(&things);
        Self { things, faults }
    }

    /// Adds to `notes` where things ended up, and what is wrong now that wasn't before.
    pub(crate) fn outcome(&self, scene: &Scene, wants: &[Want], notes: &mut Vec<String>) {
        let things = scene.things();
        notes.extend(self.whereabouts(&things, wants, notes));
        notes.extend(self.wrong(scene, wants));
    }

    /// What is wrong now that wasn't before, or still is with something that was moved.
    pub(crate) fn wrong(&self, scene: &Scene, wants: &[Want]) -> Vec<String> {
        let things = scene.things();
        let had: Vec<_> = self.faults.iter().map(key).collect();
        let moved = self.moved(&things, wants);
        let faults = scene.faults(&things);
        // What the agent wrote a reason for is no news to it.
        let meant = |fault: &Fault| match fault.ids.as_slice() {
            [a, b] => scene.allowed(&things, a, b).is_some(),
            _ => false,
        };
        let new: Vec<&Fault> = faults
            .iter()
            .filter(|fault| {
                !had.contains(&key(fault)) || fault.ids.iter().any(|id| moved.contains(&id))
            })
            .filter(|fault| !meant(fault))
            .collect();
        let mut notes: Vec<String> = new
            .iter()
            .take(MOST_FAULTS)
            .map(|fault| {
                let problem = &fault.problem;
                format!(
                    "fyi: {}; if you don't mean it, {}",
                    problem.what, problem.fix
                )
            })
            .collect();
        let more = new.len().saturating_sub(MOST_FAULTS);
        if more > 0 {
            notes.push(format!("fyi: and {more} more; look shows them"));
        }
        notes
    }

    /// The things that a sentence asked by name to have moved, and that did.
    fn moved<'a>(&self, things: &'a [Thing], wants: &[Want]) -> Vec<&'a String> {
        let asked = |thing: &Thing| {
            wants.iter().any(|want| {
                matches!(&want.wanted, Wanted::Move { target, .. }
                    if thing.name.eq_ignore_ascii_case(target.trim()))
            })
        };
        things
            .iter()
            .filter(|thing| asked(thing))
            .filter(|thing| {
                self.things.iter().any(|was| {
                    was.id == thing.id
                        && ((was.rect.x - thing.rect.x).abs() > STILL
                            || (was.rect.y - thing.rect.y).abs() > STILL)
                })
            })
            .map(|thing| &thing.id)
            .collect()
    }

    /// The cell of each thing that is new or was asked for and changed, and apart from those,
    /// of what moved without being asked and without a note saying so.
    fn whereabouts(&self, things: &[Thing], wants: &[Want], notes: &[String]) -> Option<String> {
        let targets = targets(wants);
        let named = |thing: &Thing| {
            targets.iter().any(|target| {
                thing.name.eq_ignore_ascii_case(target)
                    || thing
                        .text
                        .as_ref()
                        .is_some_and(|text| text.eq_ignore_ascii_case(target))
            })
        };
        let asked: Vec<&str> = things
            .iter()
            .filter(|thing| named(thing))
            .map(|thing| thing.id.as_str())
            .collect();
        let told = |thing: &Thing| {
            let quoted = format!("\"{}\"", thing.name);
            notes
                .iter()
                .any(|note| note.starts_with("moved ") && note.contains(&quoted))
        };
        let (mut there, mut also) = (Vec::new(), Vec::new());
        for thing in things.iter().filter(|thing| !thing.kind.joins()) {
            let Some(was) = self.things.iter().find(|was| was.id == thing.id) else {
                there.push(placed(thing));
                continue;
            };
            let moved = (was.rect.x - thing.rect.x).abs() > STILL
                || (was.rect.y - thing.rect.y).abs() > STILL;
            let resized = (was.rect.width - thing.rect.width).abs() > STILL
                || (was.rect.height - thing.rect.height).abs() > STILL;
            let wanted = asked.contains(&thing.id.as_str())
                || thing.inside.iter().any(|id| asked.contains(&id.as_str()));
            // A ring goes where what it is round goes, and an area where its parts do.
            let follows =
                thing.kind == ThingKind::Ring || (thing.titled && thing.diagram.is_some());
            if (wanted && (moved || resized)) || (moved && told(thing)) {
                there.push(placed(thing));
            } else if moved && !follows {
                also.push(placed(thing));
            }
        }
        let more = also.len().saturating_sub(MOST_MOVED);
        also.truncate(MOST_MOVED);
        let mut parts = Vec::new();
        if !there.is_empty() {
            parts.push(format!("cells: {}", there.join(", ")));
        }
        if !also.is_empty() {
            let rest = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            parts.push(format!("the app also moved {}{rest}", also.join(", ")));
        }
        (!parts.is_empty()).then(|| parts.join("; "))
    }
}
