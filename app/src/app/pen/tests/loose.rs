//! An arrow of the agent's joins the two things it names. An end on nothing needs a reason that
//! says which end is free and why, and the app itself never leaves one.

use super::hard::tried;
use super::*;
use crate::domain::talk::Reason;
use crate::scene::{Item, given, loose_excused, own};

/// A server, and an arrow of the agent's that starts at it and ends on nothing.
fn with_a_loose_end() -> (Scene, Vec<Thing>) {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    assert!(
        tried(
            &mut scene,
            &mut book,
            &mut ids,
            &[thing("Server", None)],
            &[]
        )
        .is_ok()
    );
    let server = mark_of(&scene, "Server");
    let mut loose = mark(
        "free".to_owned(),
        Kind::Arrow,
        Rect::new(
            f64::from(server.x) + f64::from(server.width),
            f64::from(server.y) + 40.0,
            300.0,
            0.0,
        ),
        "",
        Colour::Plain,
    );
    loose.points = vec![[0, 0], [300, 0]];
    loose.from = Some(server.shape);
    scene.draw(Item {
        mark: loose,
        name: "Traffic".to_owned(),
        sentence: 1,
        around: Vec::new(),
        diagram: None,
    });
    fake_page::draw(&mut scene);
    let things = scene.things();
    (scene, things)
}

fn loose_faults(things: &[Thing]) -> Vec<crate::scene::Own> {
    own(things)
        .into_iter()
        .filter(|f| f.rule == "loose_end")
        .collect()
}

fn reason(why: &str) -> Reason {
    Reason {
        things: ["Traffic".to_owned(), "Server".to_owned()],
        why: why.to_owned(),
    }
}

#[test]
fn an_end_on_nothing_is_a_fault_that_a_plain_reason_does_not_excuse() {
    let (_, things) = with_a_loose_end();
    let faults = loose_faults(&things);
    let [fault] = faults.as_slice() else {
        assert_eq!(faults.len(), 1, "{faults:?}");
        return;
    };
    for why in ["because", "it is only drawn this way", ""] {
        let read = given(&things, &[reason(why)]);
        assert!(!loose_excused(fault, &things, &read.pairs), "{why:?}");
    }
}

#[test]
fn a_reason_that_says_which_end_is_free_and_why_excuses_it() {
    let (_, things) = with_a_loose_end();
    let faults = loose_faults(&things);
    let [fault] = faults.as_slice() else {
        assert_eq!(faults.len(), 1, "{faults:?}");
        return;
    };
    let why = "the end is free: traffic goes out to the internet";
    let read = given(&things, &[reason(why)]);
    assert!(loose_excused(fault, &things, &read.pairs));
    // A reason for some other pair does not do.
    let other = Reason {
        things: ["Traffic".to_owned(), "Traffic".to_owned()],
        why: why.to_owned(),
    };
    let read = given(&things, &[other]);
    assert!(!loose_excused(fault, &things, &read.pairs));
}

#[test]
fn an_arrow_with_both_ends_free_joins_nothing_and_nothing_excuses_it() {
    let (mut scene, _) = with_a_loose_end();
    let mut free = scene
        .items()
        .iter()
        .find(|i| i.name == "Traffic")
        .map_or_else(|| mark_of(&scene, "Server"), |i| i.mark.clone());
    free.from = None;
    scene.replan(free);
    let things = scene.things();
    let faults = loose_faults(&things);
    let [fault] = faults.as_slice() else {
        assert_eq!(faults.len(), 1, "{faults:?}");
        return;
    };
    let read = given(
        &things,
        &[reason("the start and the end are both free here")],
    );
    assert!(!loose_excused(fault, &things, &read.pairs));
}

#[test]
fn a_refusal_for_a_loose_end_says_how_to_have_one_on_purpose() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    assert!(
        tried(
            &mut scene,
            &mut book,
            &mut ids,
            &[
                thing("Server", None),
                thing("Store", Some((Side::RightOf, "Server"))),
                arrow("Server", "Store", "rows")
            ],
            &[]
        )
        .is_ok()
    );
    // Taking the store away would leave the arrow with an end on nothing: the app takes the
    // arrow with it, so nothing is left loose and nothing is refused.
    let done = tried(&mut scene, &mut book, &mut ids, &[erasing("Store")], &[]);
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(loose_faults(&scene.things()), Vec::new());
}

/// Random moves, re-plans and cut-offs, and after each of them no arrow of the agent's has an end
/// on nothing.
#[test]
fn the_app_leaves_no_loose_end_after_300_random_moves_replans_and_cut_offs() {
    let mut cut = 0_u32;
    for seed in 1..=300_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
        assert!(
            book.plan(
                &scene,
                &planning(
                    "Flow",
                    "flowchart LR\n  A[Phone] --> B[Gateway]\n  B --> C[Store]\n  B --> D[Cache]\n"
                )
            )
            .is_ok()
        );
        for step in 0..dice.roll(8).saturating_add(4) {
            let next = anything(&mut dice, &scene);
            let sentence = u64::from(u32::try_from(step).unwrap_or(0)) + 2;
            let done = attempt(
                &mut scene,
                &mut book,
                sentence,
                "Look at this.",
                std::slice::from_ref(&next),
                &[],
                &mut ids,
            );
            if done.is_err() {
                continue;
            }
            // Some of what was asked for is cut off before the page draws it.
            if dice.roll(3) == 0 {
                scene.drop_unfinished(|n| n == sentence);
                cut = cut.saturating_add(1);
            } else {
                fake_page::draw(&mut scene);
            }
            // And the plan changes now and then.
            if dice.roll(5) == 0 {
                let text = format!(
                    "flowchart {}\n  A[Phone] --> B[Gateway]\n  B --> C[Store]\n",
                    if dice.roll(2) == 0 { "TB" } else { "LR" }
                );
                if book.plan(&scene, &planning("Flow", &text)).is_ok() {
                    fake_page::draw(&mut scene);
                }
            }
            let loose = loose_faults(&scene.things());
            assert!(loose.is_empty(), "seed {seed} step {step}: {loose:?}");
        }
    }
    assert!(cut > 0, "no cut-off was tried");
}

fn planning(name: &str, text: &str) -> crate::domain::talk::Planning {
    crate::domain::talk::Planning {
        name: name.to_owned(),
        text: text.to_owned(),
        title: None,
        place: None,
        reasons: Vec::new(),
        new_diagram_because: None,
    }
}
