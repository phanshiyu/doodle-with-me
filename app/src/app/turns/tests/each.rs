//! More than one finished remark handed over together: `said` is all of them joined, and `each`
//! gives them one by one. A live call joined four remarks into one `said` and the last was never
//! done.

use super::*;

fn two_remarks(sim: &mut Sim) {
    sim.remark("Add a cache.");
    sim.remark("And a queue too.");
}

#[test]
fn two_remarks_come_joined_and_one_by_one() {
    let mut sim = Sim::default();
    two_remarks(&mut sim);
    let told = listened(&sim.give(listen(1))).unwrap_or_default();
    assert_eq!(told.said.as_deref(), Some("Add a cache. And a queue too."));
    assert_eq!(told.each, ["Add a cache.", "And a queue too."]);
}

#[test]
fn one_remark_has_no_each() {
    let mut sim = Sim::default();
    sim.remark("Add a cache.");
    let told = listened(&sim.give(listen(1))).unwrap_or_default();
    assert_eq!(told.said.as_deref(), Some("Add a cache."));
    assert!(told.each.is_empty(), "{told:?}");
}

#[test]
fn a_say_that_is_cut_in_gets_them_one_by_one_too() {
    let mut sim = Sim::default();
    two_remarks(&mut sim);
    let out = sim.give(Input::Say {
        call: 1,
        text: "Sure.".to_owned(),
        draws: Draws::Nothing,
    });
    assert_eq!(
        cut_in(&out).map(|t| t.each),
        Some(vec![
            "Add a cache.".to_owned(),
            "And a queue too.".to_owned()
        ]),
        "{out:?}"
    );
}

#[test]
fn a_hook_gets_them_one_by_one_too() {
    let mut sim = Sim::default();
    two_remarks(&mut sim);
    let told = hooked(&sim.give(Input::HookAsks { hook: 1 })).unwrap_or_default();
    assert_eq!(
        told.first().map(|t| t.each.clone()),
        Some(vec![
            "Add a cache.".to_owned(),
            "And a queue too.".to_owned()
        ])
    );
}
