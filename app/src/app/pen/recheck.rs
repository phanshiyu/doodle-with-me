//! A drawing that was kept is judged again when it is really made. The board may have changed
//! since the sentence was placed: the person dragged something where it was going.

use std::collections::BTreeSet;

use crate::scene::{Act, Scene, own};

/// Takes back what a kept sentence still has to draw if it would now lie on something, as a call
/// that adds such a fault is refused, unless a reason let that pair through. Says which things.
pub(crate) fn recheck(scene: &mut Scene, sentence: u64) -> Vec<String> {
    let mut without = scene.clone();
    without.drop_unfinished(|n| n == sentence);
    let had = own(&without.things());
    let ours: BTreeSet<String> = scene
        .pending(sentence)
        .into_iter()
        .filter_map(|act| match act {
            Act::Draw(mark) => Some(mark.shape),
            _ => None,
        })
        .collect();
    let now = scene.things();
    let faults: Vec<_> = own(&now)
        .into_iter()
        .filter(|fault| !had.iter().any(|old| old.key() == fault.key()))
        .filter(|fault| fault.ids.iter().any(|id| ours.contains(id)))
        .filter(|fault| {
            !(fault.excusable()
                && fault
                    .pair()
                    .is_some_and(|(x, y)| scene.allowed(&now, x, y).is_some()))
        })
        .collect();
    if faults.is_empty() {
        return Vec::new();
    }
    let names: Vec<String> = faults.iter().map(|fault| fault.what.clone()).collect();
    scene.drop_unfinished(|n| n == sentence);
    names
}
