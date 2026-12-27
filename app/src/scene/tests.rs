use super::*;
use crate::domain::page::{Colour, Kind};

fn drawn(shape: &str, label: &str, x: i64, sentence: u64) -> Drawn {
    Drawn {
        boxed: Boxed {
            shape: shape.to_owned(),
            kind: Kind::Box,
            x,
            y: 200,
            width: 190,
            height: 92,
            label: label.to_owned(),
            colour: Colour::Blue,
        },
        sentence,
        done: false,
    }
}

fn element(id: &str, fields: &str) -> Element {
    let json = format!(r#"{{"id":"{id}","type":"arrow","version":1,{fields}}}"#);
    serde_json::from_str(&json).unwrap_or_else(|_| Element {
        id: String::new(),
        kind: String::new(),
        version: 0,
        rest: BTreeMap::new(),
    })
}

#[test]
fn a_box_the_person_changes_is_theirs_from_then_on() {
    let mut scene = Scene::default();
    scene.add(drawn("s1", "API", 100, 1));
    scene.person(
        vec![element("s1", r#""x":5,"y":6,"width":7,"height":8"#)],
        &[],
    );
    assert!(matches!(scene.shapes().as_slice(), [Shape::Element(e)] if e.id == "s1"));
    assert!(
        !scene.drop_unfinished(|_| true),
        "it is no longer half drawn"
    );
    scene.person(Vec::new(), &["s1".to_owned()]);
    assert_eq!(scene.shapes(), []);
}

#[test]
fn only_unfinished_boxes_of_stopped_sentences_go() {
    let mut scene = Scene::default();
    scene.add(drawn("s1", "A", 0, 1));
    scene.add(drawn("s2", "B", 300, 2));
    scene.add(drawn("s3", "C", 600, 3));
    assert!(scene.finish(&["s1".to_owned()]));
    assert!(scene.drop_unfinished(|sentence| sentence <= 2));
    assert_eq!(scene.shapes().len(), 2);
}

#[test]
fn a_line_running_left_takes_the_space_it_crosses() {
    let mut scene = Scene::default();
    scene.person(
        vec![element(
            "a",
            r#""x":500.4,"y":100,"width":200,"height":0,"points":[[0,0],[-200,0]]"#,
        )],
        &[],
    );
    assert_eq!(
        scene.taken(),
        [Rect {
            x: 300,
            y: 100,
            width: 400,
            height: 0
        }]
    );
}

#[test]
fn a_label_is_found_on_either_hand() {
    let mut scene = Scene::default();
    scene.add(drawn("s1", "API", 100, 1));
    assert_eq!(scene.labelled(" api ").map(|r| r.x), Some(100));
    scene.person(
        vec![
            element("p", r#""x":900,"y":0,"width":100,"height":50"#),
            element(
                "p-label",
                r#""x":920,"y":10,"width":40,"height":20,"text":"Queue","containerId":"p""#,
            ),
        ],
        &[],
    );
    assert_eq!(scene.labelled("queue").map(|r| r.x), Some(900));
    assert_eq!(scene.labelled("nothing"), None);
}

#[test]
fn a_page_cannot_fill_the_memory() {
    let mut scene = Scene::default();
    let big = format!(r#""text":"{}""#, "x".repeat(1 << 20));
    for n in 0..80 {
        scene.person(vec![element(&format!("e{n}"), &big)], &[]);
    }
    let kept = scene.shapes().len();
    assert!((60..64).contains(&kept), "{kept}");
    scene.person(Vec::new(), &["e0".to_owned()]);
    scene.person(vec![element("after", &big)], &[]);
    assert_eq!(
        scene.shapes().len(),
        kept,
        "room that is freed is used again"
    );
}
