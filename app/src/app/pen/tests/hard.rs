//! Faults of the agent's own drawing are errors that only a written reason lets through, and the
//! app puts things right first.

use std::time::Instant;

use super::*;
use crate::domain::talk::Reason;
use crate::scene::own;

use super::super::check_call;
use super::super::faults::{Refused, attempt, changed};

fn reason(a: &str, b: &str, why: &str) -> Reason {
    Reason {
        things: [a.to_owned(), b.to_owned()],
        why: why.to_owned(),
    }
}

/// One call, drawn by the page at once when it is taken.
pub(super) fn tried(
    scene: &mut Scene,
    book: &mut Book,
    ids: &mut impl FnMut() -> String,
    wants: &[Want],
    reasons: &[Reason],
) -> Result<Vec<String>, Refused> {
    let done = attempt(scene, book, 1, "Look at this.", wants, reasons, ids);
    if done.is_ok() {
        fake_page::draw(scene);
    }
    done.map(|(_, notes)| notes)
}

/// A thing shut in by four walls, and another outside. The things were put there by hand, as an
/// earlier call or the person could have, so that nothing can reach the one inside.
fn row() -> (Scene, Book, impl FnMut() -> String) {
    let (mut scene, book, ids) = (Scene::default(), Book::default(), numbered());
    for (n, (label, at)) in [
        ("Left", Rect::new(300.0, 300.0, 160.0, 90.0)),
        ("Right", Rect::new(900.0, 300.0, 160.0, 90.0)),
        ("North", Rect::new(850.0, 230.0, 260.0, 40.0)),
        ("West", Rect::new(850.0, 270.0, 40.0, 150.0)),
        ("East", Rect::new(1070.0, 270.0, 40.0, 150.0)),
        ("South", Rect::new(850.0, 420.0, 260.0, 40.0)),
    ]
    .iter()
    .enumerate()
    {
        let mut made = mark(format!("w{n}"), Kind::Box, *at, label, Colour::Plain);
        made.name(&format!("w{n}"));
        scene.draw(Item {
            mark: made,
            name: (*label).to_owned(),
            sentence: 1,
            around: Vec::new(),
            diagram: None,
        });
    }
    fake_page::draw(&mut scene);
    (scene, book, ids)
}

fn lines(scene: &Scene) -> Vec<String> {
    own(&scene.things()).into_iter().map(|f| f.what).collect()
}

#[test]
fn an_arrow_through_a_thing_is_refused_and_everything_stays_as_it_was() {
    let (mut scene, mut book, mut ids) = row();
    let (things, items) = (scene.things(), scene.items().to_vec());
    let refused = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[arrow("Left", "Right", "")],
        &[],
    );
    let Err(refused) = refused else {
        let arrow = scene
            .things()
            .into_iter()
            .find(|t| t.name == "Left to Right");
        assert!(
            refused.is_err(),
            "the arrow was drawn through a thing: {:?}",
            arrow.map(|a| (a.path, a.rect))
        );
        return;
    };
    assert!(refused.why.contains("would run through"), "{}", refused.why);
    assert!(refused.why.contains("\"Left to Right\""), "{}", refused.why);
    assert!(refused.why.contains("Nothing was said or drawn"));
    assert_eq!(refused.rules, [("through", 1)]);
    assert_eq!(scene.things(), things);
    assert_eq!(scene.items(), items);
    assert_eq!(book.diagrams.len(), 0);
}

#[test]
fn a_written_reason_lets_that_pair_through_and_lapses_when_either_moves() {
    let (mut scene, mut book, mut ids) = row();
    let wants = [arrow("Left", "Right", "")];
    let Err(refused) = tried(&mut scene, &mut book, &mut ids, &wants, &[]) else {
        assert!(tried(&mut scene, &mut book, &mut ids, &wants, &[]).is_err());
        return;
    };
    let given: Vec<Reason> = refused
        .pairs
        .iter()
        .map(|[a, b]| reason(a, b, "the line has to end at the thing inside the walls"))
        .collect();
    assert_ne!(given.len(), 0);
    let done = tried(&mut scene, &mut book, &mut ids, &wants, &given);
    assert!(done.is_ok(), "{done:?}");
    let things = scene.things();
    let id_of = |name: &str| things.iter().find(|t| t.name == name).map(|t| t.id.clone());
    let Some([a, b]) = refused.pairs.first() else {
        assert_ne!(refused.pairs.len(), 0);
        return;
    };
    let (Some(first), Some(second)) = (id_of(a), id_of(b)) else {
        assert!(id_of(a).is_some() && id_of(b).is_some());
        return;
    };
    assert!(scene.allowed(&things, &first, &second).is_some());
    // The wall is moved: the reason no longer holds.
    let wall = if a == "Left to Right" { b } else { a };
    let moved = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[moving(wall, Side::Below, "Left")],
        &[],
    );
    assert!(moved.is_ok(), "{moved:?}");
    let now = scene.things();
    assert!(scene.allowed(&now, &first, &second).is_none());
}

#[test]
fn a_reason_that_is_one_word_or_names_nothing_is_ignored_with_a_note() {
    for (given, said) in [
        (reason("Left to Right", "West", "because"), "a sentence"),
        (
            reason("Left to Right", "Nothing", "it is on purpose here"),
            "both have to be there",
        ),
    ] {
        let (mut scene, mut book, mut ids) = row();
        let refused = tried(
            &mut scene,
            &mut book,
            &mut ids,
            &[arrow("Left", "Right", "")],
            &[given],
        );
        let Err(refused) = refused else {
            assert!(refused.is_err(), "a bad reason let it through");
            return;
        };
        assert!(refused.why.contains(said), "{}", refused.why);
    }
}

#[test]
fn a_reason_for_a_pair_with_no_fault_is_ignored_with_a_note() {
    let (mut scene, mut book, mut ids) = row();
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[arrow("Left", "Middle", "")],
        &[reason(
            "Left",
            "Right",
            "they are far apart but I want to say so",
        )],
    );
    let Ok(notes) = done else {
        assert!(done.is_ok());
        return;
    };
    assert!(notes.iter().any(|n| n.contains("was ignored")), "{notes:?}");
}

/// Three boxes of the agent's lying on one another, put there by hand as an old call would have.
fn mess(scene: &mut Scene) {
    for (n, (label, x)) in [("A", 300.0), ("B", 320.0), ("C", 340.0)]
        .iter()
        .enumerate()
    {
        let mut lying = mark(
            format!("m{n}"),
            Kind::Box,
            Rect::new(*x, 300.0, 160.0, 90.0),
            label,
            Colour::Plain,
        );
        lying.name(&format!("m{n}"));
        scene.draw(Item {
            mark: lying,
            name: (*label).to_owned(),
            sentence: 1,
            around: Vec::new(),
            diagram: None,
        });
    }
    fake_page::draw(scene);
}

#[test]
fn a_drawing_that_repairs_part_of_a_mess_goes_through() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    mess(&mut scene);
    let before = lines(&scene).len();
    assert!(before >= 2, "{:?}", lines(&scene));
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[moving("B", Side::Below, "A")],
        &[],
    );
    assert!(done.is_ok(), "{done:?}");
    assert!(lines(&scene).len() < before, "{:?}", lines(&scene));
}

#[test]
fn a_fault_the_person_made_is_never_the_agents_to_answer_for() {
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
    their_box(
        &mut scene,
        "p",
        Rect::new(
            f64::from(server.x) + 20.0,
            f64::from(server.y) + 10.0,
            160.0,
            90.0,
        ),
    );
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[thing("Queue", Some((Side::RightOf, "Server")))],
        &[],
    );
    assert!(done.is_ok(), "{done:?}");
}

#[test]
fn drawings_that_are_meant_are_never_refused() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    let steps: [Vec<Want>; 4] = [
        vec![
            thing("API", None),
            thing("Queue", Some((Side::RightOf, "API"))),
        ],
        vec![arrow("API", "Queue", "jobs")],
        vec![ring(&["API", "Queue"])],
        vec![
            thing("Group", None),
            want(Wanted::Thing {
                kind: Kind::Box,
                label: "Inner".to_owned(),
                name: None,
                colour: Colour::Plain,
                count: None,
                place: Some(Place {
                    side: Side::Inside,
                    of: "Group".to_owned(),
                }),
            }),
        ],
    ];
    for step in steps {
        let done = tried(&mut scene, &mut book, &mut ids, &step, &[]);
        assert!(done.is_ok(), "{done:?}");
    }
    assert_eq!(lines(&scene), Vec::<String>::new());
}

#[test]
fn checking_a_sentence_on_a_board_of_sixty_things_takes_under_twenty_milliseconds() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    let mut dice = Dice(7);
    while scene.things().len() < 60 {
        let wanted = anything(&mut dice, &scene);
        // Whatever is refused is left out: this only builds a board.
        tried(&mut scene, &mut book, &mut ids, &[wanted], &[]).ok();
    }
    let next = || thing("One more", None);
    let mut slowest = std::time::Duration::ZERO;
    let mut shapes = 10_000_u64;
    for _ in 0..5 {
        let began = Instant::now();
        let checked = check_call(&scene, &book, "Here.", &[next()], &[], shapes);
        slowest = slowest.max(began.elapsed());
        shapes = shapes.saturating_add(10);
        assert!(checked.is_ok(), "{checked:?}");
    }
    let best = (0..5)
        .map(|_| {
            let began = Instant::now();
            check_call(&scene, &book, "Here.", &[next()], &[], shapes).ok();
            began.elapsed()
        })
        .min()
        .unwrap_or_default();
    assert!(
        best.as_millis() < 20,
        "a check took {best:?} (slowest of the first five {slowest:?}) on {} things",
        scene.things().len()
    );
}

/// A server and a storage of the agent's, and the person has dragged the storage onto the server.
fn dragged_on() -> (Scene, Book, impl FnMut() -> String) {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    let drawn = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[
            thing("Server", None),
            thing("Storage", Some((Side::RightOf, "Server"))),
        ],
        &[],
    );
    assert!(drawn.is_ok(), "{drawn:?}");
    let server = Rect::of(&mark_of(&scene, "Server"));
    let id = mark_of(&scene, "Storage").shape;
    theirs(&mut scene, &id, "rectangle", server, "#a5d8ff");
    (scene, book, ids)
}

#[test]
fn a_cut_off_move_goes_on_to_its_end_when_going_back_would_lie_on_something() {
    let (mut scene, mut book, mut ids) = dragged_on();
    let ask = asked(Wanted::Move {
        target: "Storage".to_owned(),
        place: Some(Place {
            side: Side::RightOf,
            of: "Server".to_owned(),
        }),
        diagram: None,
    });
    let (planned, _) = place(&mut scene, &mut book, 7, "Look.", &[ask], &mut ids);
    assert_ne!(planned.len(), 0);
    let (any, going) = scene.drop_unfinished_going_on(|n| n == 7);
    assert!(any);
    assert_eq!(going.len(), 1, "{going:?}");
    assert_eq!(lines(&scene), Vec::<String>::new());
    let server = Rect::of(&mark_of(&scene, "Server"));
    let storage = scene.things().into_iter().find(|t| t.name == "Storage");
    assert!(storage.is_some_and(|s| s.rect.shared(server) == 0.0));
}

#[test]
fn a_cut_off_move_still_goes_back_when_that_is_no_worse() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    assert!(
        tried(
            &mut scene,
            &mut book,
            &mut ids,
            &[
                thing("Server", None),
                thing("Storage", Some((Side::RightOf, "Server")))
            ],
            &[]
        )
        .is_ok()
    );
    let before = Rect::of(&mark_of(&scene, "Storage"));
    let ask = want(Wanted::Move {
        target: "Storage".to_owned(),
        place: Some(Place {
            side: Side::Below,
            of: "Server".to_owned(),
        }),
        diagram: None,
    });
    place(&mut scene, &mut book, 7, "Look.", &[ask], &mut ids);
    let (any, going) = scene.drop_unfinished_going_on(|n| n == 7);
    assert!(any);
    assert_eq!(going, Vec::new());
    assert_eq!(Rect::of(&mark_of(&scene, "Storage")), before);
}

/// What a random call did to the board, call after call, on 300 boards: nothing it refuses is a
/// trap (the same call with a reason for each pair, or a thing sent to the cell the refusal named,
/// is taken), and nothing it takes leaves a new fault with no reason.
#[test]
fn a_refusal_is_never_a_trap_and_nothing_taken_adds_a_fault_without_a_reason() {
    let (mut calls, mut refusals) = (0_u32, 0_u32);
    for seed in 1..=300_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
        for n in 0..dice.roll(5) {
            let at = |dice: &mut Dice| f64::from(u16::try_from(dice.roll(900)).unwrap_or(0));
            let spot = Rect::new(at(&mut dice), at(&mut dice), 140.0, 80.0);
            theirs(&mut scene, &format!("p{n}"), "rectangle", spot, "red");
        }
        for step in 0..dice.roll(10).saturating_add(4) {
            let next = anything(&mut dice, &scene);
            let (before, marks) = (
                own(&scene.things()),
                scene
                    .items()
                    .iter()
                    .map(|i| (i.mark.shape.clone(), i.mark.clone()))
                    .collect::<Vec<_>>(),
            );
            calls = calls.saturating_add(1);
            let done = attempt(
                &mut scene,
                &mut book,
                1,
                "Look at this.",
                std::slice::from_ref(&next),
                &[],
                &mut ids,
            );
            match done {
                Ok(_) => {
                    fake_page::draw(&mut scene);
                    let touched = changed(&marks, &scene);
                    let things = scene.things();
                    for fault in own(&things) {
                        let new = !before.iter().any(|old| old.key() == fault.key());
                        let mine = fault.ids.iter().any(|id| touched.contains(id));
                        let excused = fault
                            .pair()
                            .is_some_and(|(x, y)| scene.allowed(&things, x, y).is_some());
                        assert!(
                            !(new && mine) || excused,
                            "seed {seed} step {step}: {} was taken without a reason",
                            fault.what
                        );
                    }
                }
                Err(refused) => {
                    refusals = refusals.saturating_add(1);
                    let given: Vec<Reason> = refused
                        .pairs
                        .iter()
                        .map(|[a, b]| reason(a, b, "that is how I mean it to be drawn"))
                        .collect();
                    let again = attempt(
                        &mut scene.clone(),
                        &mut book.clone(),
                        1,
                        "Look at this.",
                        std::slice::from_ref(&next),
                        &given,
                        &mut ids,
                    );
                    assert!(
                        again.is_ok(),
                        "seed {seed} step {step}: {refused:?} then {again:?}"
                    );
                    // A new thing sent to the cell the refusal named is taken.
                    if let (Wanted::Thing { label, .. }, Some((_, cell))) =
                        (&next.wanted, refused.rooms.first())
                    {
                        let moved = thing(label, Some((Side::At, cell)));
                        let there = attempt(
                            &mut scene.clone(),
                            &mut book.clone(),
                            1,
                            "Look at this.",
                            &[moved],
                            &[],
                            &mut ids,
                        );
                        assert!(
                            there.is_ok(),
                            "seed {seed} step {step}: {refused:?} then {there:?}"
                        );
                    }
                }
            }
        }
    }
    // Refusals are rare: most calls are taken, and most of what could go wrong is put right first.
    assert!(
        refusals.saturating_mul(20) < calls,
        "{refusals} of {calls} calls were refused"
    );
}

fn plan_of(text: &str, reasons: Vec<Reason>) -> crate::domain::talk::Planning {
    crate::domain::talk::Planning {
        reasons,
        new_diagram_because: None,
        name: "flow".to_owned(),
        text: text.to_owned(),
        title: None,
        place: None,
    }
}

const CRAMPED: &str = "flowchart LR\n  A@{ shape: service, label: \"One\", at: \"B2\" }\n  B@{ shape: service, label: \"Two\", at: \"B2\" }\n  A --> B\n";

#[test]
fn a_plan_that_must_put_two_parts_on_each_other_is_refused_and_the_book_stays_as_it_was() {
    let (scene, mut book) = (Scene::default(), Book::default());
    let refused = book.plan(&scene, &plan_of(CRAMPED, Vec::new()));
    let Err(why) = refused else {
        assert!(refused.is_err(), "the plan was taken");
        return;
    };
    assert!(why.contains("would lie on"), "{why}");
    assert!(why.contains("The plan was not taken"), "{why}");
    assert_eq!(book.diagrams.len(), 0);
}

#[test]
fn a_written_reason_lets_a_plan_through() {
    let (scene, mut book) = (Scene::default(), Book::default());
    let reasons = vec![reason(
        "One",
        "Two",
        "they are the same service shown twice",
    )];
    let taken = book.plan(&scene, &plan_of(CRAMPED, reasons));
    assert!(taken.is_ok(), "{taken:?}");
    assert_eq!(book.diagrams.len(), 1);
}

#[test]
fn a_plan_with_arrows_that_cross_is_told_not_refused() {
    let (scene, mut book) = (Scene::default(), Book::default());
    let crossing = "flowchart LR\n  A --> D\n  B --> C\n  A --> C\n  B --> D\n";
    let taken = book.plan(&scene, &plan_of(crossing, Vec::new()));
    assert!(taken.is_ok(), "{taken:?}");
}

#[test]
fn the_parts_of_a_plan_with_a_reason_may_be_shown_on_each_other() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    let drawn = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[thing("Start", Some((Side::At, "A1")))],
        &[],
    );
    assert!(drawn.is_ok(), "{drawn:?}");
    let text = "flowchart LR\n  A@{ shape: service, label: \"Cache\", at: \"B2\" }\n  B@{ shape: service, label: \"Cache copy\", at: \"B2\" }\n  A --> B";
    let refused = book.plan(&scene, &plan_of(text, Vec::new()));
    assert!(refused.is_err());
    let given = vec![reason(
        "Cache",
        "Cache copy",
        "the copy is drawn on the cache to show it is the same data",
    )];
    let taken = book.plan(&scene, &plan_of(text, given));
    assert!(taken.is_ok(), "{taken:?}");
    // Showing both parts puts them on each other, as the reason said.
    let show = |part: &str| {
        want(Wanted::Show {
            target: part.to_owned(),
            diagram: None,
        })
    };
    let shown = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[show("Cache"), show("Cache copy")],
        &[],
    );
    assert!(shown.is_ok(), "{shown:?}");
}

#[test]
fn a_crossing_the_plan_accepted_is_not_refused_when_its_arrows_are_shown() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    // Parts put in cells so that two arrows have to cross, which the plan tells and accepts.
    let text = "flowchart LR\n  a@{ label: \"Alpha\", at: \"A1\" } -->|one| d@{ label: \"Delta\", at: \"C3\" }\n  b@{ label: \"Bravo\", at: \"A3\" } -->|two| c@{ label: \"Charlie\", at: \"C1\" }";
    let stock = book.plan(&scene, &plan_of(text, Vec::new()));
    assert!(
        stock
            .as_ref()
            .is_ok_and(|s| s.problems.iter().any(|p| p.contains("cross"))),
        "{stock:?}"
    );
    let show = |part: &str| {
        want(Wanted::Show {
            target: part.to_owned(),
            diagram: None,
        })
    };
    for part in [
        "Alpha",
        "Delta",
        "Bravo",
        "Charlie",
        "Alpha -> Delta",
        "Bravo -> Charlie",
    ] {
        let shown = tried(&mut scene, &mut book, &mut ids, &[show(part)], &[]);
        assert!(shown.is_ok(), "{part}: {shown:?}");
    }
}
