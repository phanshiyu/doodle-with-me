//! Things the person has piled on each other.

use std::collections::BTreeSet;

use super::Scene;
use super::things::{Thing, ThingKind};

/// The fewest things that make a heap.
const HEAP: usize = 3;
/// The most names given for one.
const MOST_NAMED: usize = 6;

/// Whether a thing is a shape or some words, which can be piled.
const fn pilable(thing: &Thing) -> bool {
    matches!(
        thing.kind,
        ThingKind::Box
            | ThingKind::Circle
            | ThingKind::Diamond
            | ThingKind::Text
            | ThingKind::Image
    )
}

impl Scene {
    /// The names of the things in the largest heap on the board, when three or more lie on each
    /// other. Something that holds another is not on it.
    pub(crate) fn heap(&self) -> Vec<String> {
        let things: Vec<Thing> = self.things().into_iter().filter(pilable).collect();
        let mut group: Vec<usize> = (0..things.len()).collect();
        let root = |group: &[usize], mut at: usize| {
            while let Some(&up) = group.get(at) {
                if up == at {
                    break;
                }
                at = up;
            }
            at
        };
        for (i, a) in things.iter().enumerate() {
            for (j, b) in things.iter().enumerate().skip(i.saturating_add(1)) {
                // A thing that holds a smaller one is not under it; two the same size are.
                let holds = |outer: &Thing, inner: &Thing| {
                    outer.rect.contains(inner.rect)
                        && outer.rect.width * outer.rect.height
                            > inner.rect.width * inner.rect.height * 1.3
                };
                let on = a.rect.shared(b.rect) > 0.0 && !holds(a, b) && !holds(b, a);
                if on {
                    let (x, y) = (root(&group, i), root(&group, j));
                    if let Some(slot) = group.get_mut(x) {
                        *slot = y;
                    }
                }
            }
        }
        let roots: BTreeSet<usize> = (0..things.len()).map(|i| root(&group, i)).collect();
        let heaps = roots.into_iter().map(|top| {
            things
                .iter()
                .enumerate()
                .filter(|(i, _)| root(&group, *i) == top)
                .map(|(_, t)| t)
                .collect::<Vec<_>>()
        });
        heaps
            .filter(|heap| heap.len() >= HEAP)
            .max_by_key(Vec::len)
            .map_or_else(Vec::new, |heap| {
                heap.iter()
                    .take(MOST_NAMED)
                    .map(|t| t.name.clone())
                    .collect()
            })
    }
}
