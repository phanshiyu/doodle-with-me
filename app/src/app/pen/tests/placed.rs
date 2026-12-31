//! A box the person dragged: where it is is theirs, what is on it is still the agent's.

use super::super::check_call;
use super::*;
use crate::domain::talk::Edit;
use crate::scene::{MOST_LISTED, Plans, cells_of, own, pixel};

/// What is wrong with the agent's own drawing, as sentences.
/// What lies on what. A line that runs close to a list the person put there is told, but it is
/// theirs, and not what these tests are about.
fn lines_of(scene: &Scene) -> Vec<String> {
    own(&scene.things())
        .into_iter()
        .filter(|f| !f.is_close())
        .map(|f| f.what)
        .collect()
}

fn list_want() -> Want {
    want(Wanted::List {
        heading: "Needs".to_owned(),
        lines: vec!["fast".to_owned(), "cheap".to_owned(), "safe".to_owned()],
        name: None,
        colour: Colour::Plain,
        place: None,
    })
}

fn edit(target: &str, edit: Edit) -> Want {
    want(Wanted::Line {
        target: target.to_owned(),
        edit,
    })
}

/// A server and a list, and the person drags the list by hand.
fn dragged_list() -> (Scene, Book, impl FnMut() -> String) {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    let drawn = say_on(
        &mut scene,
        &mut book,
        &mut ids,
        &[thing("Server", None), list_want()],
    );
    assert_eq!(drawn.len(), 0, "{drawn:?}");
    let shape = mark_of(&scene, "Needs").shape;
    let moved = fake_page::dragged(&scene, &shape, (240, 120));
    assert_ne!(moved.len(), 0);
    scene.person(moved, &[]);
    (scene, book, ids)
}

#[test]
fn a_thing_that_was_only_dragged_stays_the_agents_where_they_put_it() {
    let before = {
        let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
        say_on(
            &mut scene,
            &mut book,
            &mut ids,
            &[thing("Server", None), list_want()],
        );
        Rect::of(&mark_of(&scene, "Needs"))
    };
    let (scene, _, _) = dragged_list();
    let there = scene.things().into_iter().find(|t| t.name == "Needs");
    let Some(there) = there else {
        assert!(
            scene.things().iter().any(|t| t.name == "Needs"),
            "the list is gone"
        );
        return;
    };
    assert!(there.mine && scene.is_placed(&there.id), "{there:?}");
    assert!(
        (there.rect.x - (before.x + 240.0)).abs() < 1.0
            && (there.rect.y - (before.y + 120.0)).abs() < 1.0,
        "{:?} was {before:?}",
        there.rect
    );
    assert!(!scene.things().iter().any(|t| t.name == "Needs" && !t.mine));
}

#[test]
fn its_words_can_still_be_changed_without_asking() {
    let (mut scene, mut book, mut ids) = dragged_list();
    let at = Rect::of(&mark_of(&scene, "Needs"));
    for step in [
        edit("Needs", Edit::Strike("cheap".to_owned())),
        edit("Needs", Edit::Add("scalable".to_owned())),
        want(Wanted::Recolour {
            target: "Needs".to_owned(),
            colour: Colour::Green,
        }),
        edit(
            "Needs",
            Edit::Reword {
                from: "fast".to_owned(),
                to: "quick".to_owned(),
            },
        ),
    ] {
        let notes = say_on(&mut scene, &mut book, &mut ids, &[step]);
        assert!(
            !notes
                .iter()
                .any(|n| n.contains("theirs") || n.contains("they put")),
            "{notes:?}"
        );
    }
    let now = mark_of(&scene, "Needs");
    let text = now.rows.join("|");
    assert!(text.contains('~'), "{text}");
    assert!(
        text.contains("scalable") && text.contains("quick"),
        "{text}"
    );
    assert_eq!(
        (now.x, now.y),
        (pixel(at.x), pixel(at.y)),
        "the place stays where they put it"
    );
    assert_eq!(now.colour, Colour::Green);
}

#[test]
fn the_app_never_moves_it_by_itself() {
    let (mut scene, mut book, mut ids) = dragged_list();
    let at = Rect::of(&mark_of(&scene, "Needs"));
    // Things that need room, one after another, all around it.
    for label in ["Queue", "Cache", "Worker"] {
        say_on(
            &mut scene,
            &mut book,
            &mut ids,
            &[thing(label, Some((Side::RightOf, "Needs")))],
        );
    }
    for line in ["one", "two", "three", "four", "five"] {
        say_on(
            &mut scene,
            &mut book,
            &mut ids,
            &[edit("Needs", Edit::Add(line.to_owned()))],
        );
    }
    let now = Rect::of(&mark_of(&scene, "Needs"));
    assert_eq!((now.x, now.y), (at.x, at.y), "it did not move");
    assert_eq!(lines_of(&scene), Vec::<String>::new());
}

#[test]
fn moving_or_erasing_it_needs_them_to_have_asked() {
    let (mut scene, mut book, mut ids) = dragged_list();
    let at = Rect::of(&mark_of(&scene, "Needs"));
    let notes = say_on(
        &mut scene,
        &mut book,
        &mut ids,
        &[moving("Needs", Side::Below, "Server")],
    );
    assert!(notes.iter().any(|n| n.contains("they put")), "{notes:?}");
    assert_eq!(Rect::of(&mark_of(&scene, "Needs")), at);
    let notes = say_on(&mut scene, &mut book, &mut ids, &[erasing("Needs")]);
    assert!(notes.iter().any(|n| n.contains("they put")), "{notes:?}");
    assert!(scene.items().iter().any(|i| i.name == "Needs"));
    // Asked, it moves.
    let notes = say_on(
        &mut scene,
        &mut book,
        &mut ids,
        &[asked(Wanted::Move {
            target: "Needs".to_owned(),
            place: Some(Place {
                side: Side::Below,
                of: "Server".to_owned(),
            }),
            diagram: None,
        })],
    );
    assert!(!notes.iter().any(|n| n.contains("they put")), "{notes:?}");
    assert_ne!(Rect::of(&mark_of(&scene, "Needs")), at);
}

#[test]
fn what_they_wrote_on_it_is_theirs_and_never_written_over() {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    say_on(&mut scene, &mut book, &mut ids, &[thing("Server", None)]);
    let shape = mark_of(&scene, "Server").shape;
    // They change the words in it: the label's element reads differently.
    let mut elements = fake_page::dragged(&scene, &shape, (0, 0));
    for element in &mut elements {
        if element.kind == "text" {
            element.rest.insert(
                "text".to_owned(),
                crate::domain::page::Json::Text("Backend".to_owned()),
            );
        }
    }
    scene.person(elements, &[]);
    assert!(
        scene
            .things()
            .iter()
            .any(|t| !t.mine && t.text.as_deref() == Some("Backend"))
    );
    let notes = say_on(
        &mut scene,
        &mut book,
        &mut ids,
        &[want(Wanted::Reword {
            target: "Backend".to_owned(),
            to: "Frontend".to_owned(),
        })],
    );
    assert!(notes.iter().any(|n| n.contains("theirs")), "{notes:?}");
}

#[test]
fn the_map_says_what_they_put_and_shows_its_lines() {
    let (scene, _, _) = dragged_list();
    let text = scene.map(None, &Plans::default(), MOST_LISTED).text;
    assert!(text.contains("Needs: ") && text.contains("fast"), "{text}");
    assert!(text.contains("\nput: "), "{text}");
    assert!(!text.contains("theirs:"), "{text}");
    // A call that only edits it is not refused for it.
    let checked = check_call(
        &scene,
        &Book::default(),
        "Crossing one off.",
        &[edit("Needs", Edit::Strike("fast".to_owned()))],
        &[],
        100,
    );
    assert!(checked.is_ok(), "{checked:?}");
}

#[test]
fn a_list_in_a_heap_still_takes_a_line_where_it_lies() {
    let (mut scene, mut book, mut ids) = dragged_list();
    // They drag the server onto the list, so the two lie on each other by their hands.
    let list = Rect::of(&mark_of(&scene, "Needs"));
    let server = Rect::of(&mark_of(&scene, "Server"));
    let shape = mark_of(&scene, "Server").shape;
    let onto = (
        pixel(list.x + 20.0 - server.x),
        pixel(list.y + 20.0 - server.y),
    );
    scene.person(fake_page::dragged(&scene, &shape, onto), &[]);
    let line = edit("Needs", Edit::Add("scalable".to_owned()));
    // Neither refused nor moved: the line goes on the list where it is.
    let checked = check_call(
        &scene,
        &book,
        "One more.",
        std::slice::from_ref(&line),
        &[],
        100,
    );
    assert!(checked.is_ok(), "{checked:?}");
    let notes = say_on(&mut scene, &mut book, &mut ids, &[line]);
    assert!(
        !notes.iter().any(|n| n.contains("moved \"Needs\"")),
        "{notes:?}"
    );
    let now = mark_of(&scene, "Needs");
    assert_eq!((now.x, now.y), (pixel(list.x), pixel(list.y)));
    assert!(now.rows.iter().any(|row| row.contains("scalable")));
}

#[test]
fn tidying_what_they_put_needs_them_to_have_asked() {
    let (mut scene, mut book, mut ids) = dragged_list();
    let at = Rect::of(&mark_of(&scene, "Needs"));
    let tidy = want(Wanted::Tidy {
        targets: vec!["Needs".to_owned(), "Server".to_owned()],
    });
    let notes = say_on(&mut scene, &mut book, &mut ids, &[tidy]);
    assert!(notes.iter().any(|n| n.contains("they put")), "{notes:?}");
    assert_eq!(Rect::of(&mark_of(&scene, "Needs")), at);
}

/// A server and a cache joined by an arrow, and a list the person dragged to lie just above that
/// arrow, so that a longer list would touch it.
fn list_over_an_arrow() -> (Scene, Book, impl FnMut() -> String) {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    say_on(
        &mut scene,
        &mut book,
        &mut ids,
        &[
            thing("Server", Some((Side::At, "B3"))),
            thing("Cache", Some((Side::At, "H3"))),
            arrow("Server", "Cache", ""),
            list_want(),
        ],
    );
    let line = scene
        .things()
        .into_iter()
        .find(|t| t.kind.joins())
        .map(|t| t.rect);
    assert!(line.is_some(), "no arrow drawn");
    let line = line.unwrap_or_default();
    let list = Rect::of(&mark_of(&scene, "Needs"));
    // Its foot a hand's breadth above the arrow, in the middle of it.
    let onto = (
        pixel(line.x + line.width / 2.0 - list.x),
        pixel(line.y - 8.0 - (list.y + list.height)),
    );
    let shape = mark_of(&scene, "Needs").shape;
    scene.person(fake_page::dragged(&scene, &shape, onto), &[]);
    (scene, book, ids)
}

#[test]
fn a_list_they_put_by_an_arrow_can_still_grow() {
    let (mut scene, mut book, mut ids) = list_over_an_arrow();
    assert_eq!(
        lines_of(&scene),
        Vec::<String>::new(),
        "set up wrongly: {:?}",
        scene
            .things()
            .iter()
            .map(|t| (t.name.clone(), t.rect))
            .collect::<Vec<_>>()
    );
    let at = Rect::of(&mark_of(&scene, "Needs"));
    for line in ["scalable", "private", "simple"] {
        let add = edit("Needs", Edit::Add(line.to_owned()));
        let checked = check_call(
            &scene,
            &book,
            "One more.",
            std::slice::from_ref(&add),
            &[],
            100,
        );
        assert!(checked.is_ok(), "{checked:?}");
        say_on(&mut scene, &mut book, &mut ids, &[add]);
    }
    let now = mark_of(&scene, "Needs");
    assert_eq!((now.x, now.y), (pixel(at.x), pixel(at.y)));
    assert!(now.rows.iter().any(|row| row.contains("simple")));
}

#[test]
fn a_new_thing_of_the_agents_across_the_arrow_is_still_refused() {
    let (scene, book, _) = list_over_an_arrow();
    let line = scene
        .things()
        .into_iter()
        .find(|t| t.kind.joins())
        .map(|t| t.rect)
        .unwrap_or_default();
    // New, and the agent's: it answers for the arrow it would sit on, with their list near or not.
    let cell = cells_of(Rect::new(line.x + 40.0, line.y, 1.0, 1.0)).name();
    let checked = check_call(
        &scene,
        &book,
        "A gate on it.",
        &[thing("Gate", Some((Side::At, cell.as_str())))],
        &[],
        100,
    );
    assert!(checked.is_err(), "{checked:?}");
}
