use super::*;
use crate::domain::page::{Colour, Element, Shape};

fn want(label: &str, right_of: Option<&str>, on_word: Option<&str>) -> Want {
    Want {
        label: label.to_owned(),
        colour: Colour::Plain,
        right_of: right_of.map(str::to_owned),
        on_word: on_word.map(str::to_owned),
    }
}

fn numbered() -> impl FnMut() -> String {
    let mut n = 0_u32;
    move || {
        n = n.saturating_add(1);
        format!("s{n}")
    }
}

fn boxes(scene: &Scene) -> Vec<Boxed> {
    scene
        .shapes()
        .into_iter()
        .filter_map(|shape| match shape {
            Shape::Box(boxed) => Some(boxed),
            Shape::Element(_) => None,
        })
        .collect()
}

fn apart(scene: &Scene) -> bool {
    let taken = scene.taken();
    taken.iter().enumerate().all(|(i, a)| {
        taken
            .iter()
            .skip(i.saturating_add(1))
            .all(|b| !a.touches(*b, 0))
    })
}

#[test]
fn the_first_box_is_in_view_and_the_next_goes_right_of_it() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    place(&mut scene, 1, "", &[want("API", None, None)], &mut ids);
    place(&mut scene, 2, "", &[want("Queue", None, None)], &mut ids);
    let boxes = boxes(&scene);
    assert_eq!(boxes.first().map(|b| (b.x, b.y)), Some(FIRST));
    assert_eq!(
        boxes.get(1).map(|b| (b.x, b.y)),
        Some((300 + 190 + GAP, 260))
    );
    assert!(apart(&scene));
}

#[test]
fn right_of_picks_the_named_box_and_never_lands_on_another() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    for label in ["API", "Worker", "Store"] {
        place(&mut scene, 1, "", &[want(label, None, None)], &mut ids);
    }
    let (_, notes) = place(
        &mut scene,
        2,
        "",
        &[want("Queue", Some("api"), None)],
        &mut ids,
    );
    assert_eq!(notes, Vec::<String>::new());
    assert_eq!(boxes(&scene).len(), 4);
    assert!(apart(&scene));
}

#[test]
fn the_persons_shapes_are_left_uncovered() {
    let mut scene = Scene::default();
    let element: Result<Element, _> = serde_json::from_str(
        r#"{"id":"p","type":"ellipse","version":1,"x":250,"y":240,"width":400,"height":200}"#,
    );
    scene.person(element.ok().into_iter().collect(), &[]);
    place(&mut scene, 1, "", &[want("API", None, None)], numbered());
    assert_eq!(boxes(&scene).first().map(|b| b.x), Some(250 + 400 + GAP));
    assert!(apart(&scene));
}

#[test]
fn an_unknown_neighbour_and_a_missing_word_are_said() {
    let mut scene = Scene::default();
    let (planned, notes) = place(
        &mut scene,
        1,
        "A box here.",
        &[want("X", Some("nowhere"), Some("banana"))],
        numbered(),
    );
    assert_eq!(notes.len(), 2);
    assert_eq!(
        strokes(&scene, &planned, &[]).first().map(|s| s.start_ms),
        Some(0)
    );
}

#[test]
fn a_stroke_starts_on_its_word() {
    let mut scene = Scene::default();
    let text = "So the queue sits here.";
    let (planned, notes) = place(
        &mut scene,
        1,
        text,
        &[want("Queue", None, Some("Queue,"))],
        numbered(),
    );
    assert_eq!(notes, Vec::<String>::new());
    let words: Vec<Word> = ["So", "the", "queue", "sits", "here"]
        .iter()
        .zip(0_u64..)
        .map(|(text, i)| Word {
            text: (*text).to_owned(),
            start_ms: i.saturating_mul(100).saturating_add(50),
            end_ms: i.saturating_mul(100).saturating_add(140),
        })
        .collect();
    let drawn = strokes(&scene, &planned, &words);
    assert_eq!(
        drawn.first().map(|s| (s.start_ms, s.end_ms)),
        Some((250, 250 + DRAWING_MS))
    );
}
