//! What grows, and what moves, never lands on anything else.

use super::*;
use crate::domain::talk::Planning;

/// Every pair of the agent's own things that lie on each other, by name. A box and what was put
/// in it don't count.
fn on_each_other(scene: &Scene) -> Vec<(String, String)> {
    let things = scene.things();
    let mine: Vec<&Thing> = things
        .iter()
        .filter(|t| t.mine && !t.kind.joins() && takes_room(t.kind))
        .collect();
    mine.iter()
        .enumerate()
        .flat_map(|(i, a)| mine.iter().skip(i.saturating_add(1)).map(move |b| (*a, *b)))
        .filter(|(a, b)| !a.inside.contains(&b.id) && !b.inside.contains(&a.id))
        .filter(|(a, b)| a.rect.shared(b.rect) > 0.0)
        .map(|(a, b)| (a.name.clone(), b.name.clone()))
        .collect()
}

/// The person's things that lie under one of the agent's.
fn on_theirs(scene: &Scene) -> Vec<(String, String)> {
    let things = scene.things();
    let theirs: Vec<&Thing> = things.iter().filter(|t| !t.mine).collect();
    things
        .iter()
        .filter(|t| t.mine && !t.kind.joins())
        .flat_map(|a| theirs.iter().map(move |b| (a, *b)))
        .filter(|(a, b)| a.rect.shared(b.rect) > 0.0)
        .map(|(a, b)| (a.name.clone(), b.name.clone()))
        .collect()
}

fn at_of(scene: &Scene, name: &str) -> Rect {
    Rect::of(&mark_of(scene, name))
}

const SHOP: &str = "Orders do";
const HARD: &str = "Queue is hard";
const SIZE: &str = "Sizes we assume";
const LONG: &str = "Later: search, comments, recommendations";

/// Three lists side by side.
fn three_lists(scene: &mut Scene, ids: &mut impl FnMut() -> String) {
    say(
        scene,
        ids,
        &[list(
            SHOP,
            &["Take an order", "Show an order"],
            Some((Side::At, "A1")),
        )],
    );
    say(
        scene,
        ids,
        &[list(
            HARD,
            &["Answers in under 1 second", "Any device, any network"],
            Some((Side::RightOf, SHOP)),
        )],
    );
    say(
        scene,
        ids,
        &[list(
            SIZE,
            &[
                "1 million orders a day",
                "1 billion reads a day",
                "1,000 reads per order",
            ],
            Some((Side::RightOf, HARD)),
        )],
    );
}

fn add_long() -> Want {
    change(SHOP, Edit::Add(LONG.to_owned()))
}

#[test]
fn a_list_that_grows_moves_its_neighbours_along() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    three_lists(&mut scene, &mut ids);
    let was = [SHOP, HARD, SIZE].map(|n| at_of(&scene, n));
    let (_, notes) = say(&mut scene, &mut ids, &[add_long()]);
    let now = [SHOP, HARD, SIZE].map(|n| at_of(&scene, n));
    assert_eq!(on_each_other(&scene), [], "{was:?} {now:?}");
    let [shop, hard, size] = now;
    let [old_shop, old_hard, old_size] = was;
    assert_eq!((shop.x, shop.y), (old_shop.x, old_shop.y));
    assert_eq!(
        (hard.y, size.y),
        (old_hard.y, old_size.y),
        "along, not down"
    );
    assert_eq!(
        hard.x - shop.right(),
        old_hard.x - old_shop.right(),
        "the gap stays"
    );
    assert!(size.x - hard.right() >= SHAPE_GAP, "{hard:?} {size:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("moved \"Queue is hard\"")
                && n.ends_with("along to make room for \"Orders do\"")),
        "{notes:?}"
    );
}

#[test]
fn a_stop_takes_back_the_line_and_what_moved_for_it() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    three_lists(&mut scene, &mut ids);
    let was: Vec<Mark> = [SHOP, HARD, SIZE].map(|n| mark_of(&scene, n)).to_vec();
    let (planned, _) = place(
        &mut scene,
        &mut Book::default(),
        2,
        "",
        &[add_long()],
        &mut ids,
    );
    assert_eq!(planned.len(), 1, "one stroke, so one undo");
    assert_ne!(
        mark_of(&scene, HARD),
        was.get(1).cloned().unwrap_or_else(|| mark_of(&scene, SHOP))
    );
    scene.drop_unfinished(|n| n == 2);
    let now: Vec<Mark> = [SHOP, HARD, SIZE].map(|n| mark_of(&scene, n)).to_vec();
    assert_eq!(now, was);
}

#[test]
fn a_long_line_wraps() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    let long = "Orders are kept for seven years, then moved to cheaper storage and never read";
    say(&mut scene, &mut ids, &[list("Kept", &["one", long], None)]);
    let mark = mark_of(&scene, "Kept");
    assert!(mark.width <= 460, "{mark:?}");
    assert_eq!(mark.rows.len(), 2);
    let row = mark.rows.get(1).cloned().unwrap_or_default();
    assert!(row.contains("\n  "), "{row:?}");
    assert_eq!(mark.height, 60 + 3 * 22);
    // The line is still found by what it says.
    let strike = change("Kept", Edit::Strike(long.to_owned()));
    let (_, notes) = say(&mut scene, &mut ids, &[strike]);
    assert!(!notes.iter().any(|n| n.contains("no line")), "{notes:?}");
    assert!(
        mark_of(&scene, "Kept")
            .rows
            .iter()
            .any(|r| r.starts_with(STRUCK)),
    );
}

#[test]
fn what_is_theirs_stays_and_the_list_still_lands_on_nothing() {
    let beside = |at: Rect| Rect::new(at.right() + 30.0, at.y, 200.0, at.height);
    let under = |at: Rect| Rect::new(at.x, at.bottom() + 30.0, at.width, 80.0);
    let both = |at: Rect| [beside(at), under(at)];
    let cases: [&dyn Fn(Rect) -> Vec<Rect>; 3] =
        [&|at| vec![beside(at)], &|at| vec![under(at)], &|at| {
            both(at).to_vec()
        }];
    for (case, boxes) in cases.iter().enumerate() {
        let mut scene = Scene::default();
        let mut ids = numbered();
        say(
            &mut scene,
            &mut ids,
            &[list(SHOP, &["Take an order"], None)],
        );
        let drawn = boxes(at_of(&scene, SHOP));
        for (n, at) in drawn.iter().enumerate() {
            their_box(&mut scene, &format!("t{n}"), *at);
        }
        let (_, notes) = say(&mut scene, &mut ids, &[add_long()]);
        assert_eq!(on_theirs(&scene), [], "case {case}: {notes:?}");
        for (n, at) in drawn.iter().enumerate() {
            assert_eq!(where_is(&scene, &format!("t{n}")), Some(*at), "case {case}");
        }
        assert!(
            case == 1 || notes.iter().any(|note| note.contains(SHOP)),
            "case {case}: {notes:?}"
        );
    }
}

/// A board with lists and boxes packed close, some of them the person's, and a diagram. Then
/// lines are added and reworded.
#[test]
fn no_growing_edit_leaves_one_thing_on_another() {
    let mut failures = Vec::new();
    for seed in 1..=300_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut scene = Scene::default();
        let mut book = Book::default();
        let mut ids = numbered();
        if dice.roll(3) == 0 {
            let plan = Planning {
                reasons: Vec::new(),
                new_diagram_because: None,
                name: "flow".to_owned(),
                text: "flowchart LR\n  Phone --> Gateway --> Store\n".to_owned(),
                title: None,
                place: None,
            };
            assert!(book.plan(&scene, &plan).is_ok());
            for part in ["Phone", "Gateway", "Store"] {
                let shown = want(Wanted::Show {
                    target: part.to_owned(),
                    diagram: None,
                });
                say_on(&mut scene, &mut book, &mut ids, &[shown]);
            }
        }
        let mut lists: Vec<String> = Vec::new();
        for n in 0..=dice.roll(7) {
            let name = format!("L{n}");
            let side = if dice.roll(2) == 0 {
                Side::RightOf
            } else {
                Side::Below
            };
            let of = lists.get(dice.roll(lists.len().max(1))).cloned();
            let place = of.as_deref().map(|of| (side, of));
            let wants = [list(&name, &["one", "two"], place)];
            place_on(&mut scene, &mut book, &mut ids, &wants);
            lists.push(name);
        }
        let things = scene.things();
        for n in 0..dice.roll(3) {
            let Some(near) = things.get(dice.roll(things.len())) else {
                continue;
            };
            let (right, bottom) = (near.rect.right() + 20.0, near.rect.bottom() + 20.0);
            let (x, y) = *dice
                .pick(&[(right, near.rect.y), (near.rect.x, bottom), (right, bottom)])
                .unwrap_or(&(right, bottom));
            let at = Rect::new(x, y, 180.0, 90.0);
            if scene.things().iter().all(|t| t.rect.shared(at) <= 0.0) {
                their_box(&mut scene, &format!("t{n}"), at);
            }
        }
        let theirs: Vec<(String, Rect)> = scene
            .things()
            .into_iter()
            .filter(|t| !t.mine)
            .map(|t| (t.id, t.rect))
            .collect();
        for step in 0..6 {
            let Some(target) = dice.pick(&lists).cloned() else {
                continue;
            };
            let line = "word ".repeat(1_usize.saturating_add(dice.roll(16)));
            let line = format!("{step} {}", line.trim());
            let edit = if dice.roll(3) == 0 {
                Edit::Reword {
                    from: "one".to_owned(),
                    to: line,
                }
            } else {
                Edit::Add(line)
            };
            let notes = place_on(&mut scene, &mut book, &mut ids, &[change(&target, edit)]);
            let (mine, under) = (on_each_other(&scene), on_theirs(&scene));
            if !mine.is_empty() || !under.is_empty() {
                failures.push(format!(
                    "seed {seed} step {step}: {mine:?} {under:?} {notes:?}"
                ));
                break;
            }
        }
        for (id, rect) in theirs {
            if where_is(&scene, &id) != Some(rect) {
                failures.push(format!("seed {seed}: \"{id}\" of theirs moved"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of them: {:#?}",
        failures.len(),
        failures.iter().take(5).collect::<Vec<_>>()
    );
}

/// One sentence on a board that has plans, drawn at once; a list may be refused on a full one.
fn place_on(
    scene: &mut Scene,
    book: &mut Book,
    ids: &mut impl FnMut() -> String,
    wants: &[Want],
) -> Vec<String> {
    let (_, notes) = place(scene, book, 1, "Look at this.", wants, ids);
    fake_page::draw(scene);
    notes
}

#[test]
fn what_a_sentence_is_moving_is_not_in_its_own_way() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    three_lists(&mut scene, &mut ids);
    say(&mut scene, &mut ids, &[add_long()]);
    let shorter = change(
        SHOP,
        Edit::Reword {
            from: LONG.to_owned(),
            to: "Later: search, comments".to_owned(),
        },
    );
    // Put them where they were before anything made way for them.
    let back = |name: &str, cell: &str| {
        want(Wanted::Move {
            target: name.to_owned(),
            place: Some(Place {
                side: Side::At,
                of: cell.to_owned(),
            }),
            diagram: None,
        })
    };
    say(&mut scene, &mut ids, &[back(HARD, "B1")]);
    say(&mut scene, &mut ids, &[back(SIZE, "C1")]);
    let (_, notes) = say(
        &mut scene,
        &mut ids,
        &[
            shorter,
            moving(HARD, Side::RightOf, SHOP),
            moving(SIZE, Side::RightOf, HARD),
        ],
    );
    let [shop, hard, size] = [SHOP, HARD, SIZE].map(|n| at_of(&scene, n));
    assert_eq!((hard.y, size.y), (shop.y, shop.y), "level: {notes:?}");
    assert!(hard.x >= shop.right() && size.x >= hard.right());
    assert_eq!(on_each_other(&scene), []);
}

#[test]
fn a_cell_that_the_same_sentence_empties_is_free() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[at("Orders", "A1"), at("Queue", "B1")],
    );
    let to = |name: &str, cell: &str| {
        want(Wanted::Move {
            target: name.to_owned(),
            place: Some(Place {
                side: Side::At,
                of: cell.to_owned(),
            }),
            diagram: None,
        })
    };
    let (_, notes) = say(
        &mut scene,
        &mut ids,
        &[to("Orders", "B1"), to("Queue", "C1")],
    );
    assert!(!notes.iter().any(|n| n.contains("is taken")), "{notes:?}");
    assert_eq!(on_each_other(&scene), []);
}

/// A diagram of these, all shown.
fn planned(text: &str, parts: &[&str]) -> (Scene, Book, impl FnMut() -> String) {
    let mut scene = Scene::default();
    let mut book = Book::default();
    let mut ids = numbered();
    let plan = Planning {
        reasons: Vec::new(),
        new_diagram_because: None,
        name: "flow".to_owned(),
        text: text.to_owned(),
        title: Some("Taking an order".to_owned()),
        place: None,
    };
    assert!(book.plan(&scene, &plan).is_ok());
    for part in parts {
        let shown = want(Wanted::Show {
            target: (*part).to_owned(),
            diagram: None,
        });
        say_on(&mut scene, &mut book, &mut ids, &[shown]);
    }
    (scene, book, ids)
}

#[test]
fn a_list_beside_a_part_of_a_diagram_stands_right_there() {
    let cases = [(Side::RightOf, "Orders"), (Side::Below, "Clerk")];
    for (side, of) in cases {
        let (mut scene, mut book, mut ids) = planned(
            "flowchart LR\n  Clerk --> Desk --> Orders\n",
            &["Clerk", "Desk", "Orders"],
        );
        let lines = ["id: 42", "title: Soup", "by: Ana", "status: ready"];
        let wants = [list("One row", &lines, Some((side, of)))];
        let notes = say_on(&mut scene, &mut book, &mut ids, &wants);
        let anchor = scene.things().into_iter().find(|t| t.name == of);
        let row = at_of(&scene, "One row");
        assert!(
            anchor.is_some_and(|a| far(row, a.rect) <= NEAR),
            "{side:?} {of}: {row:?} {notes:?}"
        );
        assert!(
            !notes.iter().any(|n| n.contains("no room")),
            "{side:?} {of}: {notes:?}"
        );
        assert_eq!(on_each_other(&scene), [], "{side:?} {of}");
    }
}

#[test]
fn a_crowded_place_is_told_once() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("A", None)]);
    let around = walls(at_of(&scene, "A"));
    for (id, at) in ["e", "w", "n", "s"].iter().zip(around) {
        their_box(&mut scene, id, at);
    }
    let (_, notes) = say(
        &mut scene,
        &mut ids,
        &[thing("B", Some((Side::RightOf, "A")))],
    );
    let about = notes.iter().filter(|n| n.contains("room")).count();
    assert_eq!(about, 1, "{notes:?}");
}

#[test]
fn a_box_holding_a_list_that_grows_grows_round_it() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[
            thing("Service", None),
            list(SHOP, &["Take an order"], Some((Side::Inside, "Service"))),
        ],
    );
    say(
        &mut scene,
        &mut ids,
        &[list(HARD, &["Any device"], Some((Side::Inside, "Service")))],
    );
    let (planned, notes) = place(
        &mut scene,
        &mut Book::default(),
        2,
        "",
        &[add_long()],
        &mut ids,
    );
    fake_page::draw(&mut scene);
    assert_eq!(on_each_other(&scene), [], "{notes:?}");
    let outer = at_of(&scene, "Service");
    for name in [SHOP, HARD] {
        assert!(outer.contains(at_of(&scene, name)), "{name}: {notes:?}");
    }
    assert_eq!(planned.len(), 1, "one stroke, so one undo");
}
