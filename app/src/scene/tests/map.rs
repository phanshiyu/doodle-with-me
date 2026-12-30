//! The text map: what it shows of each kind of thing, and that no letter goes out without its
//! name. `app/pen/tests/map.rs` reads whole maps back.

use super::*;
use crate::domain::page::Form;

/// A box in the middle of a cell, counted from `A1` at nothing, pushed by `(dx, dy)`.
fn boxed(shape: &str, (column, row): (i32, i32), (dx, dy): (i32, i32), label: &str) -> Mark {
    let x = column
        .saturating_mul(280)
        .saturating_add(300)
        .saturating_add(dx);
    let y = row
        .saturating_mul(180)
        .saturating_add(260)
        .saturating_add(dy);
    mark(shape, Kind::Box, x, y, 180, 90, label)
}

fn scene_of(marks: Vec<Mark>) -> Scene {
    let mut scene = Scene::default();
    for made in marks {
        add(&mut scene, made, 1);
    }
    fake_page::draw(&mut scene);
    scene
}

fn read(scene: &Scene) -> String {
    scene.map(None, &Plans::default(), MOST_LISTED).text
}

#[test]
fn a_map_of_an_empty_board_says_so() {
    assert_eq!(read(&Scene::default()), "off: nothing");
}

#[test]
fn things_in_one_cell_are_written_as_they_lie() {
    let mut small = boxed("s1", (0, 0), (-40, 0), "One");
    let mut other = boxed("s2", (0, 0), (60, 0), "Two");
    (small.width, other.width) = (60, 60);
    let apart = scene_of(vec![small, other]);
    assert_eq!(read(&apart), "a One\nb Two\n  A\n1 a&b\noff: nothing");
    let lying = scene_of(vec![
        boxed("s1", (0, 0), (0, 0), "One"),
        boxed("s2", (0, 0), (20, 10), "Two"),
    ]);
    assert_eq!(read(&lying), "a One\nb Two\n  A\n1 a+b\noff: b/a overlap");
}

#[test]
fn a_map_starts_where_the_things_do_and_folds_up_long_empty_stretches() {
    let scene = scene_of(vec![
        boxed("s1", (-1, -1), (0, 0), "Before"),
        boxed("s2", (1, 0), (0, 0), "Near"),
        boxed("s3", (12, 6), (0, 0), "Far"),
    ]);
    assert_eq!(
        read(&scene),
        "a Before\nb Near\nc Far\n  -A A B ~ M\n0 a . . ~ .\n1 . . b ~ .\n2:6 empty\n\
         7 . . . ~ c\noff: nothing"
    );
}

#[test]
fn a_large_thing_has_its_block_with_its_name() {
    let mut wide = boxed("s1", (1, 1), (0, 0), "Wide");
    (wide.width, wide.height) = (460, 90);
    assert_eq!(
        read(&scene_of(vec![wide])),
        "a Wide B2:C2\n  B\n2 a\noff: nothing"
    );
}

#[test]
fn kinds_counts_and_lists_are_said_with_the_names() {
    let mut store = boxed("s1", (0, 0), (0, 0), "Store");
    store.form = Some(Form::Database);
    let mut servers = boxed("s2", (1, 0), (0, 0), "Servers");
    servers.count = Some("3".to_owned());
    let mut list = boxed("s3", (2, 0), (0, 0), "Needs");
    list.rows = vec!["• fast".to_owned(), "~• cheap".to_owned()];
    assert_eq!(
        read(&scene_of(vec![store, servers, list])),
        "a Store\nb Servers ×3\nc Needs: fast; cheap (struck)\ndatabase: a\n  A B C\n1 a b c\n\
         off: nothing"
    );
}

#[test]
fn an_area_says_what_it_holds_and_stays_out_of_the_grid() {
    let mut area = mark("s1", Kind::Box, 260, 225, 540, 160, "Storage");
    area.titled = true;
    let mut scene = scene_of(vec![
        area,
        boxed("s2", (0, 0), (0, 20), "Posts"),
        boxed("s3", (1, 0), (0, 20), "Media"),
    ]);
    scene.put_inside("s2", Some("s1"));
    scene.put_inside("s3", Some("s1"));
    let first = scene.map(None, &Plans::default(), MOST_LISTED);
    assert_eq!(
        first.text,
        "a Storage A1:B1: b,c\nb Posts\nc Media\n  A B\n1 b c\noff: nothing"
    );
    scene.told_names(&first);
    assert_eq!(read(&scene), "  A B\n1 b c\nalso: a\noff: nothing");
}

#[test]
fn what_they_drew_by_hand_has_its_guess_and_what_it_goes_round() {
    let (mut scene, ..) = tidy();
    theirs(
        &mut scene,
        pen("x", &loop_around(390.0, 305.0, 130.0, 80.0)),
    );
    theirs(&mut scene, rectangle("r", 900, 260, 180, 90, "red"));
    let map = read(&scene);
    assert!(map.contains(" drawing 1, guess circle"), "{map}");
    assert!(map.contains(" around b\n"), "{map}");
    assert!(map.contains("\ntheirs: a,d\n"), "{map}");
}

#[test]
fn a_ring_says_what_it_is_round() {
    let (mut scene, ..) = tidy();
    let ring = mark("s4", Kind::Ring, 270, 235, 240, 140, "");
    scene.draw(Item {
        mark: ring,
        name: "ring around API".to_owned(),
        sentence: 2,
        around: vec!["s1".to_owned()],
        diagram: None,
    });
    fake_page::draw(&mut scene);
    let map = read(&scene);
    assert!(map.contains("a ring around b\n"), "{map}");
    assert!(map.contains("\n1 b c\n"), "{map}");
}

#[test]
fn arrows_say_which_way_they_point_and_which_end_is_loose() {
    let (a, b, c) = (
        boxed("s1", (0, 0), (0, 0), "A one"),
        boxed("s2", (1, 0), (0, 0), "B two"),
        boxed("s3", (2, 0), (0, 0), "C three"),
    );
    let mut both = arrow("s4", &a, &b);
    both.tail = Some(crate::domain::page::Head::Arrow);
    let mut bare = arrow("s5", &b, &c);
    bare.kind = Kind::Line;
    let mut loose = arrow("s6", &a, &c);
    (loose.to, loose.label) = (None, "later".to_owned());
    let mut said = arrow("s7", &c, &a);
    said.label = "reads".to_owned();
    let scene = scene_of(vec![a, b, c, both, bare, loose, said]);
    let map = read(&scene);
    assert!(map.contains("\na>? \"later\"\n"), "{map}");
    assert!(map.contains("\nc>a \"reads\"\n"), "{map}");
    assert!(map.contains("\narrows: c>a; a<>b; b-c; a>?\n"), "{map}");
    assert!(map.contains("a>? loose: redraw"), "{map}");
    // A letter or two name the things and the arrows between them.
    let mut scene = scene;
    let mapped = scene.map(None, &Plans::default(), MOST_LISTED);
    scene.told_names(&mapped);
    assert_eq!(scene.find("b").map(|t| t.id), Some("s2".to_owned()));
    assert_eq!(scene.find("c>a").map(|t| t.id), Some("s7".to_owned()));
    assert_eq!(scene.find("a<>b").map(|t| t.id), Some("s4".to_owned()));
    assert_eq!(scene.find("c-b").map(|t| t.id), Some("s5".to_owned()));
}

#[test]
fn a_name_comes_before_a_letter() {
    let mut scene = scene_of(vec![
        boxed("s1", (0, 0), (0, 0), "b"),
        boxed("s2", (1, 0), (0, 0), "Other"),
    ]);
    let mapped = scene.map(None, &Plans::default(), MOST_LISTED);
    scene.told_names(&mapped);
    assert_eq!(scene.find("b").map(|t| t.id), Some("s1".to_owned()));
    assert_eq!(scene.find("a").map(|t| t.id), Some("s1".to_owned()));
}

#[test]
fn a_thing_high_or_low_in_its_row_is_said_unless_the_plan_put_it_there() {
    let row = |dy: i32| {
        vec![
            boxed("s1", (0, 0), (0, 0), "One"),
            boxed("s2", (1, 0), (0, dy), "Two"),
            boxed("s3", (2, 0), (0, 0), "Three"),
        ]
    };
    assert!(read(&scene_of(row(30))).ends_with("off: b low"));
    assert!(read(&scene_of(row(-30))).ends_with("off: b high"));
    assert!(read(&scene_of(row(20))).ends_with("off: nothing"));
    let planned = Plans {
        standing: std::iter::once("s2".to_owned()).collect(),
        ..Plans::default()
    };
    let text = scene_of(row(30)).map(None, &planned, MOST_LISTED).text;
    assert!(text.ends_with("off: nothing"), "{text}");
    // Alone in its row there is nothing to be out of line with.
    let alone = scene_of(vec![boxed("s1", (0, 0), (0, 30), "One")]);
    assert!(read(&alone).ends_with("off: nothing"));
}

#[test]
fn a_long_board_says_how_many_it_left_out_and_names_only_what_it_shows() {
    let marks = (0..MOST_LISTED.saturating_add(3))
        .map(|n| {
            let n = i32::try_from(n).unwrap_or(0);
            boxed(&format!("s{n}"), (n % 20, n / 20), (0, 0), &format!("T{n}"))
        })
        .collect();
    let mapped = scene_of(marks).map(None, &Plans::default(), MOST_LISTED);
    assert!(mapped.text.contains("\nand 3 more\n"), "{}", mapped.text);
    assert_eq!(mapped.named.len(), MOST_LISTED);
    // Letters go on past `z`.
    for letters in ["\nz T25\n", "\naa T26\n", "\nab T27\n"] {
        assert!(mapped.text.contains(letters), "{letters}");
    }
}

#[test]
fn a_name_goes_again_when_it_changes_and_not_otherwise() {
    let (mut scene, mut api, _) = tidy();
    let first = scene.map(None, &Plans::default(), MOST_LISTED);
    scene.told_names(&first);
    let known = read(&scene);
    assert!(known.starts_with("  A B\n"), "{known}");
    api.label = "Gateway".to_owned();
    scene.change("m".to_owned(), 2, api, Vec::new());
    fake_page::draw(&mut scene);
    assert!(read(&scene).starts_with("a API \"Gateway\"\n"));
    // The same board gives the same bytes.
    assert_eq!(read(&scene), read(&scene));
    scene.forget_all_names();
    assert_eq!(read(&scene).lines().count(), first.text.lines().count());
}
