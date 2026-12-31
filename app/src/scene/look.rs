//! What is really on the board, and what is wrong with it.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::page::Kind;
#[cfg(test)]
use crate::domain::talk::tokens;
use crate::domain::talk::{Problem, Severity};

use super::check::{Fault, check};
#[cfg(test)]
use super::map::MOST_LISTED;
use super::map::{self, Mapped, Plans};
use super::news::{called, inside};
use super::things::Thing;
use super::{Act, Scene};

/// The most things one look lists.
const MOST_THINGS: usize = 200;
/// How near a thing is to be in a close-up.
const NEARBY: f64 = 160.0;

/// Each thing as it was at a look, by id.
pub(crate) type Snapshot = BTreeMap<String, Thing>;

/// What changed since the last look.
#[derive(Debug)]
pub(crate) struct Since {
    pub(crate) lines: Vec<String>,
    pub(crate) changed: Vec<String>,
    /// What had been seen before, to put back.
    pub(crate) before: Option<Snapshot>,
}

/// A thing and its neighbours: what is joined to it, and what is close by.
fn close(things: &[Thing], middle: &Thing) -> Vec<Thing> {
    let joined = |id: &str| {
        things.iter().any(|arrow| {
            let ends: Vec<&str> = arrow.ends.iter().flatten().map(String::as_str).collect();
            ends.contains(&id) && ends.contains(&middle.id.as_str())
        })
    };
    let near: Vec<&str> = things
        .iter()
        .filter(|t| {
            t.id == middle.id
                || joined(&t.id)
                || (!t.kind.joins() && t.rect.touches(middle.rect, NEARBY))
        })
        .map(|t| t.id.as_str())
        .collect();
    things
        .iter()
        .filter(|t| {
            let ends: Vec<&str> = t.ends.iter().flatten().map(String::as_str).collect();
            near.contains(&t.id.as_str())
                || (t.kind.joins() && !ends.is_empty() && ends.iter().all(|e| near.contains(e)))
        })
        .cloned()
        .collect()
}

impl Scene {
    /// A thing and its neighbours, by id. Nothing when there is no such thing.
    pub(crate) fn near(&self, at: &str) -> Vec<String> {
        let things = self.real();
        self.find(at)
            .and_then(|found| things.iter().find(|t| t.id == found.id))
            .map_or_else(Vec::new, |middle| {
                close(&things, middle).into_iter().map(|t| t.id).collect()
            })
    }

    /// The board as it really is, as text: all of it, or `only` these, and what is wrong with it.
    /// Nothing counts as told until `told_names`.
    pub(crate) fn map(&self, only: Option<&[String]>, plans: &Plans, most: usize) -> Mapped {
        let (things, faults) = self.checked();
        let only: Option<BTreeSet<String>> = only.map(|ids| ids.iter().cloned().collect());
        map::map(&map::Board {
            things: &things,
            only: only.as_ref(),
            faults: &faults,
            plans,
            letters: &self.letters,
            placed: &self.placed,
            most,
        })
    }

    /// The agent was given this map.
    pub(crate) fn told_names(&mut self, mapped: &Mapped) {
        self.letters.told(mapped);
    }

    /// The next look is asked for what isn't there as well, or not.
    pub(crate) const fn ask_not_there(&mut self, asked: bool) {
        self.not_there = asked;
    }

    /// Something asked for that isn't there was named to the agent: not again.
    pub(crate) fn name_missed(&mut self, name: &str) {
        self.named.insert(name.to_owned());
    }

    /// The agent was given this map, which named what isn't there.
    pub(crate) fn told_missing(&mut self, mapped: &Mapped) {
        for (name, _) in &self.missed {
            if mapped.text.contains(&format!("\"{name}\" not there")) {
                self.named.insert(name.clone());
            }
        }
    }

    /// It never got one that named these after all.
    pub(crate) fn forget_names(&mut self, ids: &[String]) {
        self.letters.forget(ids);
    }

    /// It may no longer remember any name.
    pub(crate) fn forget_all_names(&mut self) {
        self.letters.forget_all();
    }

    /// The tokens of a look, the first time and once the names are known.
    #[cfg(test)]
    pub(crate) fn look_tokens(&mut self, plans: &Plans) -> (usize, usize) {
        self.forget_all_names();
        let first = self.map(None, plans, MOST_LISTED);
        self.told_names(&first);
        let later = self.map(None, plans, MOST_LISTED);
        (tokens(&first.text), tokens(&later.text))
    }

    #[cfg(test)]
    /// As `look_tokens`, for the board as the pen leaves it, without the lines that run too close:
    /// the evals that score the pen's own placing keep their floors, and count those lines
    /// on their own.
    pub(crate) fn look_tokens_without_close_lines(&mut self, plans: &Plans) -> (usize, usize) {
        self.forget_all_names();
        let (things, mut faults) = self.checked();
        faults.retain(|f| {
            !matches!(
                f.problem.rule,
                "crowded" | "beside" | "round" | "near_words"
            )
        });
        let write = |scene: &Self| {
            map::map(&map::Board {
                things: &things,
                only: None,
                faults: &faults,
                plans,
                letters: &scene.letters,
                placed: &scene.placed,
                most: MOST_LISTED,
            })
        };
        let first = write(self);
        self.told_names(&first);
        let later = write(self);
        (tokens(&first.text), tokens(&later.text))
    }

    /// Everything wrong with the board, the worst first.
    #[cfg(test)]
    pub(crate) fn problems(&self) -> Vec<Problem> {
        self.checked().1.into_iter().map(|f| f.problem).collect()
    }

    /// Everything as it is drawn, and what is wrong with it.
    fn checked(&self) -> (Vec<Thing>, Vec<Fault>) {
        let things = self.real();
        // What the agent was told is not there once is not told again, unless it asks.
        let mut absent: Vec<(String, String)> = self
            .missed
            .iter()
            .filter(|(name, _)| self.not_there || !self.named.contains(name))
            .cloned()
            .collect();
        for item in &self.items {
            // What the pen has yet to draw is not a fault.
            if things.iter().any(|t| t.id == item.mark.shape)
                || self.pending.iter().any(|p| p.id == item.mark.shape)
            {
                continue;
            }
            absent.push((item.name.clone(), "the page did not draw it".to_owned()));
        }
        let mut faults = check(&things, self.view, &absent);
        faults.extend(self.wide_rings(&things));
        faults.sort_by_key(|fault| fault.problem.severity);
        (things, faults)
    }

    /// What is wrong with `things` as the pen is to leave them, the worst first: `look`'s rules,
    /// less what they can't see.
    pub(crate) fn faults(&self, things: &[Thing]) -> Vec<Fault> {
        let mut faults = check(things, None, &[]);
        faults.extend(self.wide_rings(things));
        faults.sort_by_key(|fault| fault.problem.severity);
        faults
    }

    /// Rings that take in things they were not drawn round.
    fn wide_rings(&self, things: &[Thing]) -> Vec<Fault> {
        self.items
            .iter()
            .filter(|i| i.mark.kind == Kind::Ring && i.mark.points.is_empty())
            .filter_map(|item| {
                let ring = things.iter().find(|t| t.id == item.mark.shape)?;
                let extra: Vec<&Thing> = inside(things, ring.rect, std::slice::from_ref(&ring.id))
                    .into_iter()
                    .filter(|t| !item.around.contains(&t.id) && !t.titled)
                    .collect();
                let names: Vec<String> = extra.iter().map(|t| t.name.clone()).collect();
                (!extra.is_empty()).then(|| Fault {
                    ids: std::iter::once(ring.id.clone())
                        .chain(extra.iter().map(|t| t.id.clone()))
                        .collect(),
                    problem: Problem {
                        rule: "ring",
                        severity: Severity::Medium,
                        names: std::iter::once(ring.name.clone())
                            .chain(names.iter().cloned())
                            .collect(),
                        at: "middle",
                        what: format!("\"{}\" also holds {}", ring.name, names.join(", ")),
                        fix: "erase it, and ring only what you mean, each on its own".to_owned(),
                    },
                })
            })
            .collect()
    }

    /// What the pen has still to do, by name.
    pub(crate) fn undrawn(&self) -> Vec<String> {
        let name = |shape: &str| {
            self.items
                .iter()
                .find(|item| item.mark.shape == shape)
                .map(|item| item.name.clone())
        };
        self.pending
            .iter()
            .filter_map(|pending| match &pending.act {
                Act::Draw(mark) => name(&mark.shape),
                Act::Move { mark, .. } => name(&mark.shape).map(|n| format!("the move of {n}")),
                Act::Adjust { what, .. } => Some(format!("the change to {}", what.join(", "))),
                Act::Erase { targets } => targets
                    .first()
                    .and_then(|target| name(target))
                    .map(|n| format!("erasing {n}")),
            })
            .collect()
    }

    /// What is different from the last time this was called, whoever changed it: in words, the
    /// ids of what is new or different, and how to take this call of it back.
    pub(crate) fn since_last_look(&mut self) -> Since {
        let now: Snapshot = self
            .real()
            .into_iter()
            .map(|thing| (thing.id.clone(), thing))
            .collect();
        let before = self.looked.replace(now.clone());
        let Some(was) = &before else {
            return Since {
                lines: vec!["this is your first look".to_owned()],
                changed: now.into_keys().collect(),
                before,
            };
        };
        let mut lines: Vec<String> = was
            .iter()
            .filter(|(id, _)| !now.contains_key(*id))
            .map(|(_, was)| format!("{} is gone", called(was)))
            .collect();
        let mut changed = Vec::new();
        for (id, is) in &now {
            let name = called(is);
            let line = match was.get(id) {
                None => format!("{name} is new"),
                Some(old) if old.mine != is.mine => format!("{name} has been changed by them"),
                Some(old) if old.text != is.text => format!("{name} has new words"),
                Some(old) if old.rect != is.rect => {
                    let resized = (old.rect.width - is.rect.width).abs() > 1.0
                        || (old.rect.height - is.rect.height).abs() > 1.0;
                    let how = if resized { "changed size" } else { "moved" };
                    format!("{name} {how}")
                }
                Some(_) => continue,
            };
            lines.push(line);
            changed.push(id.clone());
        }
        let more = lines.len().saturating_sub(MOST_THINGS);
        lines.truncate(MOST_THINGS);
        if more > 0 {
            lines.push(format!("and {more} more"));
        }
        Since {
            lines,
            changed,
            before,
        }
    }

    /// The agent never got that answer, so what it last saw is what it saw before.
    pub(crate) fn unlook(&mut self, before: Option<Snapshot>) {
        self.looked = before;
    }
}
