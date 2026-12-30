//! A kept drawing is judged again when it is made, since the board may have changed.

use super::super::recheck;
use super::*;

/// A server, and a store placed for sentence 5 that the pen has not drawn yet.
fn waiting() -> (Scene, Book) {
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    say_on(&mut scene, &mut book, &mut ids, &[thing("Server", None)]);
    let store = thing("Store", Some((Side::RightOf, "Server")));
    let (planned, _) = place(
        &mut scene,
        &mut book,
        5,
        "Here is the store.",
        &[store],
        &mut ids,
    );
    assert_eq!(planned.len(), 1);
    (scene, book)
}

#[test]
fn a_kept_drawing_on_a_board_that_did_not_change_is_made() {
    let (mut scene, _) = waiting();
    assert_eq!(recheck(&mut scene, 5), Vec::<String>::new());
    assert!(scene.items().iter().any(|i| i.name == "Store"));
}

#[test]
fn a_kept_drawing_that_would_now_lie_on_a_thing_they_moved_there_stays_off() {
    let (mut scene, _) = waiting();
    // They drag the server onto the place the store was going to have.
    let (store, server) = (
        Rect::of(&mark_of(&scene, "Store")),
        mark_of(&scene, "Server"),
    );
    let by = (
        pixel(store.x - f64::from(server.x)),
        pixel(store.y - f64::from(server.y)),
    );
    scene.person(fake_page::dragged(&scene, &server.shape, by), &[]);
    let told = recheck(&mut scene, 5);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told.iter().all(|line| line.contains("Store")), "{told:?}");
    assert!(!scene.items().iter().any(|i| i.name == "Store"));
    assert_eq!(scene.taken_back(), ["\"Store\""]);
}
