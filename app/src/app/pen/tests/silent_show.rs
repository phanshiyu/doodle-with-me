//! A drawing with no sentence may show a planned part the agent has already spoken about, and
//! only that.

use super::*;
use crate::domain::talk::Planning;

const PLAN: &str = "flowchart LR\n  S[Server] --> D[(Database)]\n  S --> C{{Cache}}\n";

fn show(target: &str) -> Want {
    want(Wanted::Show {
        target: target.to_owned(),
        diagram: None,
    })
}

fn planned() -> (Scene, Book, impl FnMut() -> String) {
    let (scene, mut book) = (Scene::default(), Book::default());
    let plan = Planning {
        name: "Upload".to_owned(),
        text: PLAN.to_owned(),
        title: None,
        place: None,
        reasons: Vec::new(),
        new_diagram_because: None,
    };
    assert!(book.plan(&scene, &plan).is_ok());
    (scene, book, numbered())
}

/// What `place` says to a sentence with these words.
fn said(
    scene: &mut Scene,
    book: &mut Book,
    ids: &mut impl FnMut() -> String,
    words: &str,
    wants: &[Want],
) -> Vec<String> {
    let (_, notes) = place(scene, book, 1, words, wants, ids);
    notes
}

#[test]
fn a_part_never_spoken_about_cannot_be_shown_without_a_sentence() {
    let (mut scene, mut book, mut ids) = planned();
    let notes = said(&mut scene, &mut book, &mut ids, "", &[show("Server")]);
    assert!(
        notes.iter().any(|n| n.contains("say a sentence")),
        "{notes:?}"
    );
    assert!(!scene.items().iter().any(|i| i.name == "Server"));
}

#[test]
fn a_part_that_was_spoken_about_and_cut_off_comes_back_without_a_sentence() {
    let (mut scene, mut book, mut ids) = planned();
    said(
        &mut scene,
        &mut book,
        &mut ids,
        "Here is the server.",
        &[show("Server")],
    );
    // The person cut in before the pen drew it.
    scene.drop_unfinished(|n| n == 1);
    assert!(!scene.items().iter().any(|i| i.name == "Server"));
    let notes = said(&mut scene, &mut book, &mut ids, "", &[show("Server")]);
    assert!(
        !notes.iter().any(|n| n.contains("say a sentence")),
        "{notes:?}"
    );
    assert!(scene.items().iter().any(|i| i.name == "Server"));
    // Another part, not spoken about, still needs its sentence.
    let notes = said(&mut scene, &mut book, &mut ids, "", &[show("Cache")]);
    assert!(
        notes.iter().any(|n| n.contains("say a sentence")),
        "{notes:?}"
    );
}
