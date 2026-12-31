//! One diagram at a time, one person in it, and new things beside it.

use super::hard::tried;
use super::*;
use crate::domain::talk::{Planning, Reason};

const SMALL: &str = "flowchart LR\n  S[Server] -->|stores| D[(Database)]\n";
const OTHER: &str = "flowchart LR\n  Phone --> Gateway\n";

fn planning(name: &str, text: &str, why: Option<&str>) -> Planning {
    Planning {
        name: name.to_owned(),
        text: text.to_owned(),
        title: None,
        place: None,
        reasons: Vec::new(),
        new_diagram_because: why.map(str::to_owned),
    }
}

/// A plan, with all of it shown.
fn shown() -> (Scene, Book, impl FnMut() -> String) {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    assert!(book.plan(&scene, &planning("Upload", SMALL, None)).is_ok());
    say_on(
        &mut scene,
        &mut book,
        &mut ids,
        &[
            want(Wanted::Show {
                target: "Server".to_owned(),
                diagram: None,
            }),
            want(Wanted::Show {
                target: "Database".to_owned(),
                diagram: None,
            }),
        ],
    );
    (scene, book, ids)
}

#[test]
fn a_new_name_is_refused_while_a_diagram_of_the_agents_is_on_the_board() {
    let (scene, mut book, _) = shown();
    let refused = book.plan(&scene, &planning("Phone app", OTHER, None));
    let Err(why) = refused else {
        assert!(refused.is_err(), "a second diagram was taken");
        return;
    };
    assert!(why.starts_with("refused: "), "{why}");
    assert!(
        why.contains("\"Upload\"") && why.contains("new_diagram_because"),
        "{why}"
    );
    assert_eq!(book.diagrams.len(), 1, "the book is as it was");
}

#[test]
fn a_real_reason_lets_another_diagram_in_and_a_scrap_of_one_does_not() {
    let (scene, mut book, _) = shown();
    assert!(
        book.plan(&scene, &planning("Phone app", OTHER, Some("because")))
            .is_err()
    );
    assert!(
        book.plan(&scene, &planning("Phone app", OTHER, Some("")))
            .is_err()
    );
    let why = "The phone app is a different system from the upload flow";
    assert!(
        book.plan(&scene, &planning("Phone app", OTHER, Some(why)))
            .is_ok()
    );
    assert_eq!(book.diagrams.len(), 2);
}

const WHY: &str = "The phone app is a different system from the upload flow";

#[test]
fn a_new_name_over_parts_that_are_on_the_board_is_refused_whatever_the_reason() {
    let (scene, mut book, _) = shown();
    // The old diagram's parts are in it again: it is the same diagram under another name.
    let grown =
        "flowchart LR\n  U[User] --> S[Server]\n  S -->|stores| D[(Database)]\n  S --> C[Cache]\n";
    for why in [
        None,
        Some(WHY),
        Some("It replaces the two-part sketch, keeping its server and database in the full site"),
    ] {
        let refused = book.plan(&scene, &planning("Video site", grown, why));
        let Err(why) = refused else {
            assert!(refused.is_err(), "a copy of the diagram was taken");
            return;
        };
        assert!(
            why.contains("\"Upload\"") && why.contains("plan that name again"),
            "{why}"
        );
        assert!(why.contains("Server") && why.contains("Database"), "{why}");
    }
    assert_eq!(book.diagrams.len(), 1, "the book is as it was");
}

#[test]
fn one_part_in_common_with_a_small_diagram_is_half_of_it() {
    // One of two labels is half of the old diagram.
    let (scene, mut book, _) = shown();
    let text = "flowchart LR\n  S[Server] --> Q[Queue]\n  Q --> W[Worker]\n  W --> M[Mailer]\n";
    assert!(
        book.plan(&scene, &planning("Mail", text, Some(WHY)))
            .is_err()
    );
}

#[test]
fn a_different_diagram_with_nothing_in_common_still_goes_in_with_a_reason() {
    let (scene, mut book, _) = shown();
    assert!(
        book.plan(&scene, &planning("Phone app", OTHER, Some(WHY)))
            .is_ok()
    );
}

#[test]
fn the_same_name_changes_the_diagram_and_a_first_one_needs_no_reason() {
    let (scene, mut book, _) = shown();
    let changed = format!("{SMALL}  S --> Q[[Queue]]\n");
    assert!(
        book.plan(&scene, &planning("Upload", &changed, None))
            .is_ok()
    );
    assert_eq!(book.diagrams.len(), 1);
    let (empty, mut fresh) = (Scene::default(), Book::default());
    assert!(fresh.plan(&empty, &planning("First", SMALL, None)).is_ok());
    // Planned but not drawn yet, so nothing of its is on the board: another may be planned.
    assert!(fresh.plan(&empty, &planning("Second", OTHER, None)).is_ok());
}

fn person(label: &str) -> Want {
    want(Wanted::Thing {
        kind: Kind::Circle,
        label: label.to_owned(),
        name: None,
        colour: Colour::Blue,
        count: None,
        place: None,
    })
}

#[test]
fn a_second_person_is_refused_without_a_reason_and_told_to_draw_an_arrow() {
    let (mut scene, mut book, mut ids) = shown();
    assert!(tried(&mut scene, &mut book, &mut ids, &[person("User")], &[]).is_ok());
    let refused = tried(&mut scene, &mut book, &mut ids, &[person("Viewer")], &[]);
    let Err(refused) = refused else {
        assert!(refused.is_err(), "a second person was taken");
        return;
    };
    assert!(
        refused.why.contains("second person") && refused.why.contains("arrow"),
        "{}",
        refused.why
    );
    assert!(
        !scene.items().iter().any(|i| i.name == "Viewer"),
        "nothing of it was drawn"
    );
    // With a reason, two people are two people.
    let reason = Reason {
        things: ["User".to_owned(), "Viewer".to_owned()],
        why: "the viewer only reads and never uploads, so they are another person".to_owned(),
    };
    let done = tried(
        &mut scene,
        &mut book,
        &mut ids,
        &[person("Viewer")],
        &[reason],
    );
    assert!(done.is_ok(), "{done:?}");
}

#[test]
fn people_with_names_of_their_own_are_two_people() {
    let (mut scene, mut book, mut ids) = shown();
    for name in ["User", "Alice", "Bob", "Admin"] {
        let done = tried(&mut scene, &mut book, &mut ids, &[person(name)], &[]);
        assert!(done.is_ok(), "{name}: {done:?}");
    }
}

#[test]
fn a_thing_with_no_place_goes_next_to_the_diagram_not_far_off() {
    let (mut scene, mut book, mut ids) = shown();
    for label in ["Cache", "Queue", "Worker"] {
        say_on(&mut scene, &mut book, &mut ids, &[thing(label, None)]);
    }
    let Some((_, room)) = book.drawn_room(&scene) else {
        assert!(
            book.drawn_room(&scene).is_some(),
            "the diagram is not on the board"
        );
        return;
    };
    for label in ["Cache", "Queue", "Worker"] {
        let at = Rect::of(&mark_of(&scene, label));
        assert!(
            far(at, room) <= 300.0,
            "{label} is {} from the diagram",
            far(at, room)
        );
    }
}
