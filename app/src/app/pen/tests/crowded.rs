//! Lines that run too close to something are errors like an overlap: the app puts right what it
//! can, and what is left is refused with both lines named, what is wrong with the distance and
//! the length, and one change that works. Only a written reason lets it through.

use std::io::Write;

use super::super::faults::Refused;
use super::hard::tried;
use super::*;
use crate::domain::talk::Reason;
use crate::scene::own;

/// A thing put on the board as an earlier call, or the person, could have.
fn put(scene: &mut Scene, n: usize, label: &str, at: Rect) {
    let mut made = mark(format!("w{n}"), Kind::Box, at, label, Colour::Plain);
    made.name(&format!("w{n}"));
    scene.draw(Item {
        mark: made,
        name: label.to_owned(),
        sentence: 1,
        around: Vec::new(),
        diagram: None,
    });
}

/// A corridor along the line from "Left" to "Right", shut above and below by two things as wide as
/// the board, so that the app cannot lead an arrow another way. "Near" lies 10 px under where
/// that line goes, and the cell under it is free.
fn corridor() -> (Scene, Book, impl FnMut() -> String) {
    let mut scene = Scene::default();
    for (n, (label, at)) in [
        ("Left", Rect::new(250.0, 215.0, 120.0, 60.0)),
        ("Right", Rect::new(900.0, 215.0, 120.0, 60.0)),
        ("Near", Rect::new(500.0, 255.0, 120.0, 60.0)),
        ("Ceiling", Rect::new(-1500.0, 120.0, 4500.0, 80.0)),
        ("Floor", Rect::new(-1500.0, 330.0, 4500.0, 80.0)),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut scene, n, label, at);
    }
    fake_page::draw(&mut scene);
    (scene, Book::default(), numbered())
}

/// The same, with nothing above or below, so that the app can lead the arrow round "Near".
fn open() -> (Scene, Book, impl FnMut() -> String) {
    let mut scene = Scene::default();
    for (n, (label, at)) in [
        ("Left", Rect::new(250.0, 215.0, 120.0, 60.0)),
        ("Right", Rect::new(900.0, 215.0, 120.0, 60.0)),
        ("Near", Rect::new(500.0, 255.0, 120.0, 60.0)),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut scene, n, label, at);
    }
    fake_page::draw(&mut scene);
    (scene, Book::default(), numbered())
}

fn reason(a: &str, b: &str, why: &str) -> Reason {
    Reason {
        things: [a.to_owned(), b.to_owned()],
        why: why.to_owned(),
    }
}

fn kinds(scene: &Scene) -> Vec<&'static str> {
    own(&scene.things()).into_iter().map(|f| f.rule).collect()
}

/// The words between the first `open` and the next `close` after it.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let from = text.find(open)?.checked_add(open.len())?;
    let rest = text.get(from..)?;
    rest.get(..rest.find(close)?)
}

/// What an agent does with the advice in a refusal: reads it, and changes its call.
fn followed(why: &str, wants: &[Want]) -> Option<Vec<Want>> {
    if let Some(moved) = between(why, "one change that works: move \"", " with at") {
        let (target, cell) = moved.split_once("\" to ")?;
        let mut more = wants.to_vec();
        more.push(moving(target, Side::At, cell));
        return Some(more);
    }
    let arrow = between(why, "one change that works: leave out the arrow \"", "\"")?;
    let (from, to) = arrow.split_once(" \u{2192} ")?;
    let mut left = false;
    Some(
        wants
            .iter()
            .filter(|want| {
                let is = !left
                    && matches!(&want.wanted, Wanted::Link { from: f, to: t, .. } if f == from && t == to);
                left |= is;
                !is
            })
            .cloned()
            .collect(),
    )
}

#[test]
fn an_arrow_10_px_beside_a_thing_is_refused_with_both_named_and_a_change_that_works() {
    let (mut scene, mut book, mut ids) = corridor();
    let (things, items) = (scene.things(), scene.items().to_vec());
    let wants = [arrow("Left", "Right", "")];
    let refused = tried(&mut scene, &mut book, &mut ids, &wants, &[]);
    let Err(refused) = refused else {
        assert!(refused.is_err(), "the arrow was drawn 10 px from a thing");
        return;
    };
    // Both lines by name, the arrow by its two ends, and what is wrong with distance and length.
    assert!(
        refused
            .why
            .contains("\"Left \u{2192} Right\" would run 10 px from \"Near\" for "),
        "{}",
        refused.why
    );
    assert!(
        refused.why.contains(" px; an arrow keeps 24 px"),
        "{}",
        refused.why
    );
    assert!(refused.why.contains("Nothing was said or drawn"));
    assert_eq!(refused.rules, [("beside", 1)]);
    // Nothing of it reached the board.
    assert_eq!(scene.things(), things);
    assert_eq!(scene.items(), items);
    // The one change it names is taken.
    let Some(again) = followed(&refused.why, &wants) else {
        assert!(followed(&refused.why, &wants).is_some(), "{}", refused.why);
        return;
    };
    let done = tried(&mut scene, &mut book, &mut ids, &again, &[]);
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(kinds(&scene), Vec::<&str>::new());
}

#[test]
fn what_the_app_can_lead_round_it_does_without_a_word() {
    let (mut scene, mut book, mut ids) = open();
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[arrow("Left", "Right", "")],
        &[],
    );
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(kinds(&scene), Vec::<&str>::new());
}

#[test]
fn a_written_reason_for_that_pair_lets_it_through_and_nothing_else() {
    let (mut scene, mut book, mut ids) = corridor();
    let wants = [arrow("Left", "Right", "")];
    let Err(refused) = tried(&mut scene, &mut book, &mut ids, &wants, &[]) else {
        assert!(tried(&mut scene, &mut book, &mut ids, &wants, &[]).is_err());
        return;
    };
    // Said as the refusal says it: the arrow by its two ends.
    let said = reason(
        "Left \u{2192} Right",
        "Near",
        "the arrow has to pass the box that close, there is no other way",
    );
    let done = tried(&mut scene, &mut book, &mut ids, &wants, &[said]);
    assert!(done.is_ok(), "{done:?} after {refused:?}");
    // By the names the refusal listed it is let through just the same.
    let (mut scene, mut book, mut ids) = corridor();
    let given: Vec<Reason> = refused
        .pairs
        .iter()
        .map(|[a, b]| reason(a, b, "the arrow has to pass the box that close"))
        .collect();
    assert_eq!(given.len(), 1);
    let done = tried(&mut scene, &mut book, &mut ids, &wants, &given);
    assert!(done.is_ok(), "{done:?}");
    // The reason is for that pair: a second arrow to the same box is refused again.
    put(&mut scene, 9, "Far", Rect::new(250.0, 340.0, 120.0, 60.0));
    fake_page::draw(&mut scene);
    let other = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[arrow("Far", "Right", "")],
        &[],
    );
    assert!(other.is_err(), "{other:?}");
}

/// An arrow of the agent's from an earlier call, between two things on the board.
fn old_arrow(scene: &mut Scene, n: usize, (from, to): (&str, &str), way: &[[i32; 2]]) {
    let mut made = mark(
        format!("a{n}"),
        Kind::Arrow,
        Rect::around(
            &way.iter()
                .map(|p| (f64::from(p[0]), f64::from(p[1])))
                .collect::<Vec<_>>(),
        )
        .unwrap_or_default(),
        "",
        Colour::Plain,
    );
    let first = way.first().copied().unwrap_or([0, 0]);
    made.x = first[0];
    made.y = first[1];
    made.points = way
        .iter()
        .map(|p| [p[0].saturating_sub(first[0]), p[1].saturating_sub(first[1])])
        .collect();
    made.from = scene
        .things()
        .iter()
        .find(|t| t.name == from)
        .map(|t| t.id.clone());
    made.to = scene
        .things()
        .iter()
        .find(|t| t.name == to)
        .map(|t| t.id.clone());
    made.name(&format!("a{n}"));
    scene.draw(Item {
        mark: made,
        name: format!("{from} to {to}"),
        sentence: 1,
        around: Vec::new(),
        diagram: None,
    });
}

#[test]
fn two_arrows_10_px_apart_for_a_long_way_are_told_with_both_named_by_their_ends() {
    let mut scene = Scene::default();
    for (n, (label, at)) in [
        ("A", Rect::new(250.0, 215.0, 120.0, 60.0)),
        ("B", Rect::new(900.0, 215.0, 120.0, 60.0)),
        ("C", Rect::new(250.0, 100.0, 120.0, 60.0)),
        ("D", Rect::new(900.0, 100.0, 120.0, 60.0)),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut scene, n, label, at);
    }
    old_arrow(&mut scene, 1, ("A", "B"), &[[376, 245], [894, 245]]);
    old_arrow(&mut scene, 2, ("C", "D"), &[[376, 235], [894, 235]]);
    fake_page::draw(&mut scene);
    let found = own(&scene.things());
    let said: Vec<&str> = found
        .iter()
        .filter(|f| f.rule == "crowded")
        .map(|f| f.what.as_str())
        .collect();
    assert_eq!(said.len(), 1, "{found:?}");
    assert!(
        said.iter().all(|what| what.contains("\"A \u{2192} B\"")
            && what.contains("\"C \u{2192} D\"")
            && what.contains(" px from ")
            && what.contains("for 518 px")),
        "{said:?}"
    );
}

#[test]
fn arrows_that_meet_at_one_side_for_under_40_px_are_not_crowded() {
    let (mut scene, mut book, mut ids) = open();
    put(&mut scene, 7, "Up", Rect::new(250.0, 100.0, 120.0, 60.0));
    fake_page::draw(&mut scene);
    // Two arrows reach "Left" from above and from the right and part at once.
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[arrow("Up", "Left", ""), arrow("Right", "Left", "")],
        &[],
    );
    assert!(done.is_ok(), "{done:?}");
}

#[test]
fn a_fault_that_was_there_before_the_call_is_not_the_calls() {
    let (mut scene, mut book, mut ids) = corridor();
    let wants = [arrow("Left", "Right", "")];
    let reasons = [reason(
        "Left \u{2192} Right",
        "Near",
        "the arrow has to pass the box that close",
    )];
    assert!(tried(&mut scene, &mut book, &mut ids, &wants, &reasons).is_ok());
    // The pair is still too close, and a call about something else goes through.
    put(
        &mut scene,
        9,
        "Elsewhere",
        Rect::new(250.0, 1200.0, 120.0, 60.0),
    );
    fake_page::draw(&mut scene);
    assert!(kinds(&scene).contains(&"beside"));
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[thing("Extra", Some((Side::RightOf, "Elsewhere")))],
        &[],
    );
    assert!(done.is_ok(), "{done:?}");
}

#[test]
fn what_the_person_put_beside_an_arrow_is_not_the_agents_to_answer_for() {
    let (mut scene, mut book, mut ids) = open();
    assert!(
        tried(
            &mut scene,
            &mut book,
            &mut ids,
            &[arrow("Left", "Right", "")],
            &[]
        )
        .is_ok()
    );
    // They drag a box of their own under the arrow.
    let path = scene
        .things()
        .into_iter()
        .find(|t| t.name == "Left to Right")
        .map(|t| t.path);
    let y = path.and_then(|p| p.first().map(|p| p.1)).unwrap_or(245.0);
    their_box(&mut scene, "p1", Rect::new(560.0, y + 12.0, 160.0, 90.0));
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[thing("Later", Some((Side::Below, "Right")))],
        &[],
    );
    assert!(done.is_ok(), "{done:?}");
}

#[test]
fn look_names_a_line_that_is_too_close_once_as_a_fyi() {
    let (mut scene, mut ids) = {
        let (scene, _, ids) = corridor();
        (scene, ids)
    };
    let first = replied(
        &mut scene,
        &mut ids,
        "Left to right.",
        &[arrow("Left", "Right", "")],
    );
    let found = faults(&first);
    assert!(
        found
            .iter()
            .any(|note| note.contains("would run 10 px from \"Near\"")),
        "{first:?}"
    );
    let next = replied(
        &mut scene,
        &mut ids,
        "Something else.",
        &[thing("Extra", Some((Side::RightOf, "Right")))],
    );
    assert!(
        faults(&next).iter().all(|note| !note.contains("\"Near\"")),
        "{next:?}"
    );
    assert!(problems(&scene).iter().any(|p| p.rule == "beside"));
}

/// A pair of names, whichever comes first.
fn unordered(pair: &[String; 2]) -> [&String; 2] {
    let [a, b] = pair;
    if a <= b { [a, b] } else { [b, a] }
}

/// Whether something of what the refusal names is gone from `again`, and nothing new was refused.
fn mended(first: &Refused, again: &Result<Vec<String>, Refused>) -> bool {
    match again {
        Ok(_) => true,
        Err(left) => {
            left.pairs.len() < first.pairs.len()
                && left
                    .pairs
                    .iter()
                    .all(|p| first.pairs.iter().any(|q| unordered(q) == unordered(p)))
        }
    }
}

/// 300 boards of things put where an earlier call or the person could have put them, and a few
/// arrows drawn between them, one call each. Each piece of advice in each refusal is followed on
/// its own and must clear what it was about without a new refusal; the first piece, followed again
/// and again, leaves fewer pairs refused each time; and a reason for each pair is always taken too.
#[test]
fn every_piece_of_advice_is_followed_and_works_over_300_boards() {
    let (mut calls, mut refusals, mut pieces, mut bare) = (0_u32, 0_u32, 0_u32, 0_u32);
    for seed in 1..=300_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
        let things = dice.roll(6).saturating_add(5);
        for n in 0..things {
            let spot = |dice: &mut Dice, most: usize| {
                f64::from(u16::try_from(dice.roll(most)).unwrap_or(0))
            };
            let at = Rect::new(
                spot(&mut dice, 1_300),
                spot(&mut dice, 700),
                spot(&mut dice, 100).max(60.0) + 60.0,
                spot(&mut dice, 50).max(20.0) + 30.0,
            );
            put(&mut scene, n, &format!("T{n}"), at);
        }
        fake_page::draw(&mut scene);
        for _ in 0..dice.roll(4).saturating_add(3) {
            let (a, b) = (dice.roll(things), dice.roll(things));
            if a == b {
                continue;
            }
            let wants = [arrow(&format!("T{a}"), &format!("T{b}"), "")];
            calls = calls.saturating_add(1);
            let first = tried(&mut scene.clone(), &mut book.clone(), &mut ids, &wants, &[]);
            let Err(refused) = first else {
                drop(tried(&mut scene, &mut book, &mut ids, &wants, &[]));
                continue;
            };
            refusals = refusals.saturating_add(1);
            // Every piece of advice, on its own.
            for mend in &refused.mends {
                pieces = pieces.saturating_add(1);
                let again = tried(
                    &mut scene.clone(),
                    &mut book.clone(),
                    &mut ids,
                    &mend.apply(&wants),
                    &[],
                );
                assert!(
                    mended(&refused, &again),
                    "seed {seed}: {mend:?} after {}: {again:?}",
                    refused.why
                );
            }
            // The first piece, again and again: each time fewer pairs are refused, until the call is
            // taken or what is left is a fault that has no advice, which a reason clears.
            let mut now = wants.to_vec();
            let mut said = refused.clone();
            for _ in 0..8 {
                let Some(mend) = said.mends.first() else {
                    break;
                };
                now = mend.apply(&now);
                match tried(&mut scene.clone(), &mut book.clone(), &mut ids, &now, &[]) {
                    Ok(_) => break,
                    Err(more) => {
                        assert!(
                            more.pairs.len() < said.pairs.len(),
                            "seed {seed}: the advice went round in a circle: {} then {}",
                            said.why,
                            more.why
                        );
                        said = more;
                    }
                }
            }
            if refused.mends.is_empty() {
                bare = bare.saturating_add(1);
            }
            // And a reason for each pair is always taken.
            let given: Vec<Reason> = refused
                .pairs
                .iter()
                .map(|[x, y]| reason(x, y, "that is how I mean it to be drawn"))
                .collect();
            let by_reason = tried(
                &mut scene.clone(),
                &mut book.clone(),
                &mut ids,
                &wants,
                &given,
            );
            assert!(
                by_reason.is_ok(),
                "seed {seed}: {by_reason:?} after {}",
                refused.why
            );
            // The board goes on with the arrow, so later calls have more to run close to.
            drop(tried(&mut scene, &mut book, &mut ids, &wants, &given));
        }
    }
    assert!(
        writeln!(
            std::io::stdout(),
            "300 boards: {calls} arrows drawn, {refusals} refused, {pieces} pieces of advice followed, {bare} refusals with none"
        )
        .is_ok()
    );
    assert_ne!(refusals, 0, "the boards never ran a line close to anything");
}
