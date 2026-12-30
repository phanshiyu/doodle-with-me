//! What was asked for and isn't there is named once, and then it is out of `look`, unless the
//! agent asks for it.

use super::*;

fn off(scene: &Scene) -> String {
    scene
        .map(None, &Plans::default(), MOST_LISTED)
        .text
        .lines()
        .find(|line| line.starts_with("off:"))
        .unwrap_or("")
        .to_owned()
}

fn cut_off_store() -> Scene {
    let (mut scene, ..) = tidy();
    add(
        &mut scene,
        mark("s4", Kind::Box, 900, 260, 180, 90, "Store"),
        2,
    );
    scene.drop_unfinished(|sentence| sentence == 2);
    scene
}

#[test]
fn a_cut_off_thing_is_in_look_until_the_agent_has_been_told_of_it() {
    let scene = cut_off_store();
    assert!(
        off(&scene).contains("\"Store\" not there"),
        "{}",
        off(&scene)
    );
}

#[test]
fn once_told_it_is_out_of_look_unless_look_asks_for_it() {
    let mut scene = cut_off_store();
    assert_eq!(scene.taken_back(), ["\"Store\""]);
    assert!(!off(&scene).contains("Store"), "{}", off(&scene));
    scene.ask_not_there(true);
    assert!(
        off(&scene).contains("\"Store\" not there"),
        "{}",
        off(&scene)
    );
    scene.ask_not_there(false);
    assert!(!off(&scene).contains("Store"), "{}", off(&scene));
}

#[test]
fn an_answer_that_never_arrived_has_not_told_it() {
    let mut scene = cut_off_store();
    let held = scene.taken_back();
    scene.still_taken_back(held);
    assert!(
        off(&scene).contains("\"Store\" not there"),
        "{}",
        off(&scene)
    );
}

#[test]
fn a_look_that_listed_it_names_it_once() {
    let mut scene = cut_off_store();
    let mapped = scene.map(None, &Plans::default(), MOST_LISTED);
    assert!(mapped.text.contains("\"Store\" not there"));
    scene.told_missing(&mapped);
    assert!(!off(&scene).contains("Store"), "{}", off(&scene));
}

#[test]
fn drawn_after_all_it_is_not_missing_and_a_new_cut_off_is_named_again() {
    let mut scene = cut_off_store();
    scene.taken_back();
    add(
        &mut scene,
        mark("s5", Kind::Box, 900, 260, 180, 90, "Store"),
        3,
    );
    fake_page::draw(&mut scene);
    assert!(!off(&scene).contains("not there"), "{}", off(&scene));
    scene.erase("e9".to_owned(), 4, vec!["s5".to_owned()]);
    scene.finish(&["e9".to_owned()]);
    add(
        &mut scene,
        mark("s6", Kind::Box, 900, 260, 180, 90, "Store"),
        5,
    );
    scene.drop_unfinished(|sentence| sentence == 5);
    assert!(
        off(&scene).contains("\"Store\" not there"),
        "{}",
        off(&scene)
    );
}
