use crate::app::layout::Book;
use std::fmt::Write;

use super::*;
use crate::domain::page::{Element, Shape};
use crate::domain::talk::Problem;
use crate::scene::fake_page::{self, element};

fn thing(label: &str, place: Option<(Side, &str)>) -> Want {
    shaped(Kind::Box, label, place)
}

fn shaped(kind: Kind, label: &str, place: Option<(Side, &str)>) -> Want {
    want(Wanted::Thing {
        kind,
        label: label.to_owned(),
        name: None,
        colour: Colour::Plain,
        count: None,
        place: place.map(|(side, of)| Place {
            side,
            of: of.to_owned(),
        }),
    })
}

fn arrow(from: &str, to: &str, label: &str) -> Want {
    want(Wanted::Link {
        kind: Kind::Arrow,
        from: from.to_owned(),
        to: to.to_owned(),
        label: label.to_owned(),
        name: None,
        colour: Colour::Plain,
        via: Vec::new(),
    })
}

fn moving(target: &str, side: Side, of: &str) -> Want {
    want(Wanted::Move {
        target: target.to_owned(),
        place: Some(Place {
            side,
            of: of.to_owned(),
        }),
        diagram: None,
    })
}

fn erasing(target: &str) -> Want {
    want(Wanted::Erase {
        target: target.to_owned(),
    })
}

const fn want(wanted: Wanted) -> Want {
    Want {
        they_asked: false,
        wanted,
        on_word: None,
    }
}

fn numbered() -> impl FnMut() -> String {
    let mut n = 0_u32;
    move || {
        n = n.saturating_add(1);
        format!("s{n}")
    }
}

/// One sentence asking for these, drawn by the page at once.
fn say(
    scene: &mut Scene,
    ids: &mut impl FnMut() -> String,
    wants: &[Want],
) -> (Vec<Planned>, Vec<String>) {
    let out = place(scene, &mut Book::default(), 1, "", wants, ids);
    fake_page::draw(scene);
    out
}

fn mark_of(scene: &Scene, name: &str) -> Mark {
    let found = scene.items().iter().find(|item| item.name == name);
    assert!(found.is_some(), "there is no {name}");
    found.map_or_else(
        || {
            mark(
                String::new(),
                Kind::Box,
                Rect::new(0.0, 0.0, 0.0, 0.0),
                "",
                Colour::Plain,
            )
        },
        |item| item.mark.clone(),
    )
}

fn theirs(scene: &mut Scene, id: &str, kind: &str, at: Rect, fill: &str) {
    let made = element(serde_json::json!({
        "id": id, "type": kind, "version": 1, "x": at.x, "y": at.y,
        "width": at.width, "height": at.height, "backgroundColor": fill,
    }));
    scene.person(made.into_iter().collect(), &[]);
}

#[test]
fn rows_and_columns_line_up() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[
            thing("API", None),
            thing("Queue", Some((Side::RightOf, "API"))),
            thing("Database", Some((Side::Below, "API"))),
            thing("Cache", Some((Side::Below, "API"))),
        ],
    );
    let (api, queue) = (mark_of(&scene, "API"), mark_of(&scene, "Queue"));
    let (base, cache) = (mark_of(&scene, "Database"), mark_of(&scene, "Cache"));
    assert_eq!((api.x, api.y), (300, 260));
    assert_eq!(queue.y, api.y, "one row");
    assert_eq!(
        queue.x,
        api.x.saturating_add(api.width).saturating_add(100),
        "evenly spaced"
    );
    let middle = |m: &Mark| m.x.saturating_add(m.width / 2);
    assert_eq!(middle(&base), middle(&api), "one column");
    assert_eq!(cache.y, base.y, "children share a row");
}

#[test]
fn the_persons_shapes_are_left_uncovered() {
    let mut scene = Scene::default();
    theirs(
        &mut scene,
        "p",
        "ellipse",
        Rect::new(250.0, 240.0, 400.0, 200.0),
        "red",
    );
    say(&mut scene, &mut numbered(), &[thing("API", None)]);
    let api = Rect::of(&mark_of(&scene, "API"));
    assert!(!api.touches(Rect::new(250.0, 240.0, 400.0, 200.0), 0.0));
}

#[test]
fn a_box_grows_to_hold_what_goes_inside_it() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[thing("Cloud", None), thing("Next", None)],
    );
    say(
        &mut scene,
        &mut ids,
        &[thing("API", Some((Side::Inside, "Cloud")))],
    );
    say(
        &mut scene,
        &mut ids,
        &[thing("Worker", Some((Side::Inside, "Cloud")))],
    );
    say(
        &mut scene,
        &mut ids,
        &[thing("Store", Some((Side::Inside, "Cloud")))],
    );
    let cloud = mark_of(&scene, "Cloud");
    assert!(cloud.titled);
    let next = Rect::of(&mark_of(&scene, "Next"));
    assert!(!Rect::of(&cloud).touches(next, 0.0));
    let inside: Vec<Rect> = ["API", "Worker", "Store"]
        .map(|n| Rect::of(&mark_of(&scene, n)))
        .into();
    for (i, child) in inside.iter().enumerate() {
        assert!(Rect::of(&cloud).contains(*child), "{child:?} in {cloud:?}");
        assert!(
            inside
                .iter()
                .skip(i.saturating_add(1))
                .all(|o| !o.touches(*child, 0.0))
        );
    }
    assert_eq!(problems(&scene), []);
}

#[test]
fn a_container_and_its_children_said_at_once_need_no_growing() {
    let mut scene = Scene::default();
    let (planned, _) = say(
        &mut scene,
        &mut numbered(),
        &[
            thing("Backend", None),
            thing("API", Some((Side::Inside, "Backend"))),
            thing("Jobs", Some((Side::Inside, "Backend"))),
        ],
    );
    assert_eq!(planned.len(), 3, "no move to grow it");
    assert_eq!(problems(&scene), []);
}

#[test]
fn an_arrow_runs_from_edge_to_edge_and_round_what_is_between() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[
            thing("A", None),
            thing("B", Some((Side::RightOf, "A"))),
            thing("C", Some((Side::RightOf, "B"))),
            arrow("A", "C", "skips"),
            arrow("A", "B", ""),
        ],
    );
    let (a, b, c) = (
        mark_of(&scene, "A"),
        mark_of(&scene, "B"),
        mark_of(&scene, "C"),
    );
    let round = mark_of(&scene, "skips");
    assert!(round.points.len() > 2);
    assert_eq!(
        (round.from.as_ref(), round.to.as_ref()),
        (Some(&a.shape), Some(&c.shape))
    );
    assert!(!Rect::of(&b).grown(-2.0).crossed(&path_of(&round)));
    let straight = mark_of(&scene, "A to B");
    let path = path_of(&straight);
    assert_eq!(path.len(), 2);
    for (end, shape) in path.iter().copied().zip([&a, &b]) {
        let far = Rect::of(shape).distance(end);
        assert!((3.0..10.0).contains(&far), "{far}");
    }
}

#[test]
fn a_taken_name_gets_a_number_and_is_said() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("API", None)]);
    let named = want(Wanted::Thing {
        kind: Kind::Box,
        label: "API".to_owned(),
        name: Some("API".to_owned()),
        colour: Colour::Plain,
        count: None,
        place: None,
    });
    let (_, notes) = say(&mut scene, &mut ids, &[named]);
    assert!(notes.iter().any(|n| n.contains("\"API 2\"")), "{notes:?}");
}

#[test]
fn a_thing_asked_for_again_is_a_quiet_note_and_never_a_second_one() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    let (planned, _) = say(&mut scene, &mut ids, &[thing("API", None)]);
    assert_eq!(planned.len(), 1);
    // Still on its way: the pen has not finished it.
    let (again, notes) = place_unfinished(&mut scene, &mut ids, &[thing("api", None)]);
    assert_eq!(again, Vec::new(), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("already")), "{notes:?}");
    assert_eq!(
        scene
            .items()
            .iter()
            .filter(|i| i.name.eq_ignore_ascii_case("api"))
            .count(),
        1
    );
}

/// As `say`, but the page has not drawn it.
fn place_unfinished(
    scene: &mut Scene,
    ids: &mut impl FnMut() -> String,
    wants: &[Want],
) -> (Vec<Planned>, Vec<String>) {
    place(scene, &mut Book::default(), 2, "Again.", wants, ids)
}

#[test]
fn what_cannot_be_drawn_is_said_and_remembered() {
    let mut scene = Scene::default();
    theirs(
        &mut scene,
        "p",
        "rectangle",
        Rect::new(0.0, 0.0, 100.0, 60.0),
        "red",
    );
    let mut ids = numbered();
    let (planned, notes) = say(
        &mut scene,
        &mut ids,
        &[
            arrow("nothing", "nowhere", "x"),
            erasing("box 1"),
            moving("box 1", Side::Below, "box 1"),
        ],
    );
    assert_eq!(planned, Vec::new());
    assert!(
        notes.iter().any(|n| n.contains("just asked you to erase")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.contains("just asked you to move")),
        "{notes:?}"
    );
    // It was said in these notes, so a look leaves it out, unless it is asked for what isn't there.
    assert_eq!(problems(&scene).len(), 0);
    scene.ask_not_there(true);
    let missing: Vec<String> = problems(&scene).into_iter().map(|p| p.what).collect();
    assert_eq!(
        missing.len(),
        1,
        "a refused change leaves nothing missing: {missing:?}"
    );
}

#[test]
fn a_moved_thing_takes_its_arrows_and_a_stop_puts_them_back() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[
            thing("API", None),
            thing("Cache", None),
            arrow("API", "Cache", ""),
        ],
    );
    let before = scene.shapes();
    let (planned, notes) = place(
        &mut scene,
        &mut Book::default(),
        2,
        "",
        &[moving("Cache", Side::Below, "API")],
        &mut ids,
    );
    assert_eq!(notes, Vec::<String>::new());
    let drawn = strokes(&scene, &planned, &[]);
    assert!(matches!(drawn.as_slice(), [Stroke::Move { also, .. }] if also.len() == 1));
    let (api, cache) = (mark_of(&scene, "API"), mark_of(&scene, "Cache"));
    assert!(cache.y > api.y.saturating_add(api.height));
    assert!(scene.drop_unfinished(|sentence| sentence == 2));
    assert_eq!(scene.shapes(), before);
}

#[test]
fn erasing_takes_the_arrows_too_and_a_stop_keeps_them() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[
            thing("API", None),
            thing("Cache", None),
            arrow("API", "Cache", ""),
        ],
    );
    let before = scene.shapes();
    let (_, notes) = place(
        &mut scene,
        &mut Book::default(),
        2,
        "",
        &[erasing("Cache")],
        &mut ids,
    );
    assert!(notes.iter().any(|n| n.contains("also takes")), "{notes:?}");
    // They stay until the pen has wiped them.
    assert_eq!(scene.shapes().len(), 3);
    assert!(scene.find("Cache").is_none() && scene.find("API to Cache").is_none());
    assert!(scene.drop_unfinished(|_| true));
    assert_eq!(scene.shapes(), before);
}

#[test]
fn strokes_follow_the_words_and_one_another() {
    let mut scene = Scene::default();
    let mut first = thing("Queue", None);
    first.on_word = Some("Queue,".to_owned());
    let mut second = thing("Worker", None);
    second.on_word = Some("queue".to_owned());
    let (planned, notes) = place(
        &mut scene,
        &mut Book::default(),
        1,
        "So the queue sits here.",
        &[first, second],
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
    let times: Vec<(u64, u64)> = strokes(&scene, &planned, &words)
        .iter()
        .map(|stroke| match stroke {
            Stroke::Draw {
                start_ms, end_ms, ..
            }
            | Stroke::Move {
                start_ms, end_ms, ..
            }
            | Stroke::Erase {
                start_ms, end_ms, ..
            }
            | Stroke::Adjust {
                start_ms, end_ms, ..
            } => (*start_ms, *end_ms),
        })
        .collect();
    assert_eq!(times.first().map(|t| t.0), Some(250));
    assert_eq!(
        times.get(1).map(|t| t.0),
        times.first().map(|t| t.1),
        "one after the other"
    );
}

#[test]
fn what_a_stop_takes_back_is_reported_missing_until_it_is_drawn() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    let wants = [thing("Cache", None)];
    place(&mut scene, &mut Book::default(), 1, "", &wants, &mut ids);
    assert!(scene.drop_unfinished(|_| true));
    assert!(
        problems(&scene)
            .iter()
            .any(|p| p.rule == "missing" && p.names == ["Cache"]),
        "{:?}",
        problems(&scene)
    );
    say(&mut scene, &mut ids, &wants);
    assert_eq!(problems(&scene), []);
}

fn problems(scene: &Scene) -> Vec<Problem> {
    scene.problems()
}

fn through(problem: &Problem) -> bool {
    problem.rule == "through"
}

/// Numbers that look random and are the same every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let sides = u64::try_from(sides).unwrap_or(1);
        usize::try_from(self.0.checked_rem(sides).unwrap_or(0)).unwrap_or(0)
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> Option<&'a T> {
        from.get(self.roll(from.len()))
    }

    fn label(&mut self) -> String {
        let mut label = String::new();
        for i in 0..=self.roll(3) {
            let word = self.pick(&[
                "API",
                "Queue",
                "Feed service",
                "DB",
                "Cache",
                "Upload worker",
                "CDN",
            ]);
            write!(
                label,
                "{}{}",
                if i > 0 { " " } else { "" },
                word.unwrap_or(&"x")
            )
            .ok();
        }
        label.chars().take(40).collect()
    }
}

/// One thing somebody drawing a design might ask for, about what is already there.
fn anything(dice: &mut Dice, scene: &Scene) -> Want {
    let things = scene.things();
    let shapes: Vec<&Thing> = things.iter().filter(|t| t.kind.solid()).collect();
    let near = dice.pick(&shapes).map(|t| t.name.clone());
    let side = *dice
        .pick(&[Side::RightOf, Side::LeftOf, Side::Above, Side::Below])
        .unwrap_or(&Side::Below);
    let kind = *dice
        .pick(&[
            Kind::Box,
            Kind::Box,
            Kind::Circle,
            Kind::Diamond,
            Kind::Text,
        ])
        .unwrap_or(&Kind::Box);
    let label = dice.label();
    let Some(near) = near else {
        return shaped(kind, &label, None);
    };
    match dice.roll(12) {
        0..=2 => {
            let other = dice
                .pick(&shapes)
                .map_or_else(String::new, |t| t.name.clone());
            let words = if dice.roll(3) == 0 { "reads" } else { "" };
            arrow(&near, &other, words)
        }
        3 => shaped(kind, &label, Some((Side::Inside, &near))),
        4 => moving(
            &near,
            side,
            &dice
                .pick(&shapes)
                .map_or_else(String::new, |t| t.name.clone()),
        ),
        5 => erasing(&near),
        6 => shaped(kind, &label, None),
        _ => shaped(kind, &label, Some((side, &near))),
    }
}

/// Nothing lands on anything, arrows stay tied at both ends, and words fit.
#[test]
fn many_random_boards_stay_tidy() {
    let (mut arrows, mut through_boards) = (0_u32, 0_u32);
    let mut failures = Vec::new();
    for seed in 1..=300_u64 {
        // Spread the seeds out.
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut scene = Scene::default();
        let mut ids = numbered();
        // Some seeds start with the person's own shapes about.
        for n in 0..dice.roll(5) {
            let at = |dice: &mut Dice| f64::from(u16::try_from(dice.roll(900)).unwrap_or(0));
            let spot = Rect::new(at(&mut dice), at(&mut dice), 140.0, 80.0);
            theirs(&mut scene, &format!("p{n}"), "rectangle", spot, "red");
        }
        let theirs_before: Vec<Element> = scene
            .shapes()
            .into_iter()
            .filter_map(|shape| match shape {
                Shape::Element(element) => Some(element),
                Shape::Mark(_) => None,
            })
            .collect();
        let mut asked = Vec::new();
        for _ in 0..dice.roll(10).saturating_add(4) {
            let next = anything(&mut dice, &scene);
            say(&mut scene, &mut ids, std::slice::from_ref(&next));
            asked.push(next);
            let bad: Vec<Problem> = problems(&scene)
                .into_iter()
                .filter(|p| !(through(p) || p.rule == "missing" || p.what.contains("lie on")))
                // These boards are laid by `place` alone: what a call does about lines that
                // run too close, and what it refuses, is tested with `attempt`.
                .filter(|p| !matches!(p.rule, "crowded" | "beside" | "round" | "near_words"))
                .collect();
            if !bad.is_empty() {
                let what: Vec<&str> = bad.iter().map(|p| p.what.as_str()).collect();
                failures.push(format!("seed {seed} at step {}: {what:?}", asked.len()));
                break;
            }
        }
        let kept = scene.shapes();
        assert!(
            theirs_before
                .iter()
                .all(|e| kept.contains(&Shape::Element(e.clone()))),
            "seed {seed}"
        );
        let things = scene.things();
        for one in things.iter().filter(|t| t.kind.joins()) {
            arrows = arrows.saturating_add(1);
            for (end, at) in one.ends.iter().zip([one.path.first(), one.path.last()]) {
                let shape = things.iter().find(|t| Some(&t.id) == end.as_ref());
                let far = shape.zip(at).map(|(shape, at)| shape.rect.distance(*at));
                if far.is_none_or(|far| far >= 12.0) {
                    failures.push(format!("seed {seed}: {} ends {far:?} away", one.name));
                }
            }
        }
        through_boards =
            through_boards.saturating_add(u32::from(problems(&scene).iter().any(through)));
    }
    assert!(failures.is_empty(), "{failures:#?}");
    // "Where they can": a few boards have an arrow with no clean way.
    assert!(arrows > 300, "{arrows}");
    assert!(
        through_boards.saturating_mul(10) < 300,
        "{through_boards} boards of 300 have an arrow through a shape"
    );
}

#[test]
fn forty_five_things_keep_their_names_and_stay_apart() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    let mut last = "Phone".to_owned();
    say(&mut scene, &mut ids, &[thing(&last, None)]);
    for n in 0..22 {
        let name = format!("Service {n}");
        let side = if n % 4 == 0 {
            Side::Below
        } else {
            Side::RightOf
        };
        say(
            &mut scene,
            &mut ids,
            &[thing(&name, Some((side, &last))), arrow(&last, &name, "")],
        );
        last = name;
    }
    let (things, problems) = (scene.things(), scene.problems());
    assert_eq!(things.len(), 45);
    let mut names: Vec<&str> = things.iter().map(|t| t.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 45);
    let bad: Vec<&Problem> = problems.iter().filter(|p| !through(p)).collect();
    assert_eq!(bad, Vec::<&Problem>::new());
}

#[test]
fn the_plan_is_put_right_before_the_pen_moves() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("A", None), thing("B", None)]);
    // A shape planned on top of another, and an arrow planned through a third.
    let (a, b) = (mark_of(&scene, "A"), mark_of(&scene, "B"));
    let mut planned = Vec::new();
    let mut lying = mark("s9".to_owned(), Kind::Box, Rect::of(&a), "C", Colour::Plain);
    lying.x = lying.x.saturating_add(20);
    scene.draw(Item {
        mark: lying,
        name: "C".to_owned(),
        sentence: 2,
        around: Vec::new(),
        diagram: None,
    });
    planned.push(Planned {
        shape: "s9".to_owned(),
        word: None,
        on_word: None,
    });
    let mut notes = Vec::new();
    mend(&mut scene, &planned, &mut notes);
    let moved = Rect::of(&mark_of(&scene, "C"));
    assert!(!moved.touches(Rect::of(&a), 0.0) && !moved.touches(Rect::of(&b), 0.0));
    assert!(notes.iter().any(|n| n.contains("moved \"C\"")), "{notes:?}");
    assert!(matches!(scene.act("s9"), Some(Act::Draw(m)) if Rect::of(m) == moved));
}

#[test]
fn each_thing_starts_on_the_word_that_names_it() {
    let mut scene = Scene::default();
    let wants = [thing("API", None), thing("Queue", None)];
    let text = "The API puts jobs on a queue.";
    let (planned, notes) = place(
        &mut scene,
        &mut Book::default(),
        1,
        text,
        &wants,
        numbered(),
    );
    assert_eq!(notes, Vec::<String>::new());
    let words: Vec<Word> = text
        .split_whitespace()
        .zip(0_u64..)
        .map(|(text, i)| Word {
            text: text.to_owned(),
            start_ms: i.saturating_mul(1_000),
            end_ms: i.saturating_mul(1_000).saturating_add(900),
        })
        .collect();
    let starts: Vec<u64> = strokes(&scene, &planned, &words)
        .iter()
        .filter_map(|stroke| match stroke {
            Stroke::Draw { start_ms, .. } => Some(*start_ms),
            _ => None,
        })
        .collect();
    assert_eq!(starts, [1_000, 6_000]);
}

#[test]
fn a_thing_put_inside_what_they_drew_goes_right_there() {
    let mut scene = Scene::default();
    let made = element(serde_json::json!({
        "id": "f", "type": "freedraw", "version": 1, "x": 600, "y": 500,
        "points": [[0, 0], [80, -40], [160, 0], [80, 40], [0, 0]],
    }));
    scene.person(made.into_iter().collect(), &[]);
    let (_, notes) = say(
        &mut scene,
        &mut numbered(),
        &[thing("Cache", Some((Side::Inside, "drawing 1")))],
    );
    assert_eq!(notes, Vec::<String>::new());
    assert_eq!(Rect::of(&mark_of(&scene, "Cache")).centre(), (680.0, 500.0));
}

#[test]
fn only_a_path_goes_over_something() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    theirs(
        &mut scene,
        "p",
        "rectangle",
        Rect::new(600.0, 600.0, 200.0, 100.0),
        "red",
    );
    let (planned, notes) = say(
        &mut scene,
        &mut ids,
        &[thing("A", Some((Side::Over, "box 1")))],
    );
    assert_eq!(planned, Vec::new());
    assert!(notes.iter().any(|n| n.contains("only a path")), "{notes:?}");
    say(&mut scene, &mut ids, &[thing("B", None)]);
    let (_, notes) = say(&mut scene, &mut ids, &[moving("B", Side::Over, "box 1")]);
    assert!(notes.iter().any(|n| n.contains("only a path")), "{notes:?}");
}

/// Two containers in the same place used to send `grow` round for ever.
#[test]
fn containers_in_the_same_place_do_not_grow_each_other_for_ever() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("A", None)]);
    for n in 0..4 {
        say(
            &mut scene,
            &mut ids,
            &[thing(&format!("child {n}"), Some((Side::Inside, "A")))],
        );
    }
    let a = mark_of(&scene, "A");
    let mut twin = a.clone();
    twin.shape = "twin".to_owned();
    scene.draw(Item {
        mark: twin,
        name: "B".to_owned(),
        sentence: 1,
        around: Vec::new(),
        diagram: None,
    });
    scene.put_inside("twin", Some(&a.shape));
    scene.put_inside(&a.shape, Some("twin"));
    assert_eq!(
        scene.around("twin"),
        std::slice::from_ref(&a.shape),
        "no loop"
    );
    say(
        &mut scene,
        &mut ids,
        &[thing("C", Some((Side::Inside, "B")))],
    );
}

#[test]
fn moving_a_container_says_that_their_things_stay() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[thing("Cloud", None), thing("Far", None)],
    );
    say(
        &mut scene,
        &mut ids,
        &[thing("API", Some((Side::Inside, "Cloud")))],
    );
    let cloud = Rect::of(&mark_of(&scene, "Cloud"));
    let inside = Rect::new(cloud.right() - 30.0, cloud.bottom() - 30.0, 20.0, 20.0);
    theirs(&mut scene, "p", "rectangle", inside, "red");
    let (_, notes) = say(&mut scene, &mut ids, &[moving("Cloud", Side::Below, "Far")]);
    assert!(
        notes.iter().any(|n| n.contains("is theirs and stays")),
        "{notes:?}"
    );
}

#[test]
fn a_full_board_takes_no_more_and_loses_nothing() {
    let mut scene = Scene::default();
    for n in 0..1_500 {
        scene.draw(Item {
            mark: mark(
                format!("k{n}"),
                Kind::Box,
                Rect::new(f64::from(n) * 200.0, 0.0, 100.0, 60.0),
                "",
                Colour::Plain,
            ),
            name: format!("k{n}"),
            sentence: 1,
            around: Vec::new(),
            diagram: None,
        });
    }
    let (planned, notes) = say(&mut scene, &mut numbered(), &[thing("One more", None)]);
    assert_eq!(planned, Vec::new());
    assert!(notes.iter().any(|n| n.contains("full")), "{notes:?}");
    assert!(scene.item("k0").is_some());
}

fn at(label: &str, cell: &str) -> Want {
    thing(label, Some((Side::At, cell)))
}

#[test]
fn a_taken_cell_is_not_drawn_over() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    theirs(
        &mut scene,
        "p",
        "rectangle",
        Rect::new(830.0, 440.0, 180.0, 90.0),
        "red",
    );
    say(&mut scene, &mut ids, &[at("API", "B2")]);
    let (_, notes) = say(&mut scene, &mut ids, &[at("Queue", "B2"), at("Jobs", "C2")]);
    let cell = |name: &str| crate::scene::cells_of(Rect::of(&mark_of(&scene, name))).name();
    assert_eq!(cell("API"), "B2");
    assert_ne!(cell("Queue"), "B2");
    assert_ne!(cell("Jobs"), "C2", "theirs is there");
    assert!(
        notes.iter().any(|n| n.starts_with("B2 is taken")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.starts_with("C2 is taken")),
        "{notes:?}"
    );
    assert_eq!(problems(&scene), []);
}

#[test]
fn a_move_to_a_block_of_cells_resizes() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[at("API", "A1")]);
    say(&mut scene, &mut ids, &[moving("API", Side::At, "C3:D3")]);
    let api = mark_of(&scene, "API");
    assert_eq!(api.width, 460, "as wide as two cells less their room");
    assert_eq!(crate::scene::cells_of(Rect::of(&api)).name(), "C3:D3");
}

/// Whatever is put in cells, in whatever order, nothing of the agent's lies on anything, and
/// each thing is in the middle of its cell.
#[test]
fn random_cells_never_overlap() {
    for seed in 1..80_u64 {
        let mut dice = Dice(seed);
        let mut scene = Scene::default();
        let mut ids = numbered();
        for n in 0..25 {
            let column = ["-B", "-A", "A", "B", "C", "D"]
                .get(dice.roll(6))
                .copied()
                .unwrap_or("A");
            let cell = format!("{column}{}", dice.roll(4));
            say(&mut scene, &mut ids, &[at(&format!("thing {n}"), &cell)]);
        }
        let rects: Vec<Rect> = scene.items().iter().map(|i| Rect::of(&i.mark)).collect();
        assert_eq!(rects.len(), 25, "seed {seed}");
        for (i, a) in rects.iter().enumerate() {
            let middle = crate::scene::Cell::of(a.centre()).rect().centre();
            assert!(
                (middle.0 - a.centre().0).abs() <= 1.0 && (middle.1 - a.centre().1).abs() <= 1.0,
                "seed {seed}: {a:?}"
            );
            for b in rects.iter().skip(i.saturating_add(1)) {
                assert!(a.shared(*b) <= 0.0, "seed {seed}: {a:?} on {b:?}");
            }
        }
    }
}

fn ring(around: &[&str]) -> Want {
    want(Wanted::Ring {
        around: around.iter().map(|s| (*s).to_owned()).collect(),
        name: None,
        colour: Colour::Plain,
    })
}

#[test]
fn an_arrow_is_pointed_out_by_a_line_over_it_not_a_circle() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[thing("Shopper", None), at("Till", "E4")],
    );
    say(&mut scene, &mut ids, &[arrow("Shopper", "Till", "")]);
    say(&mut scene, &mut ids, &[ring(&["Shopper to Till"])]);
    let over = mark_of(&scene, "ring around Shopper to Till");
    let under = mark_of(&scene, "Shopper to Till");
    assert_eq!(over.points, under.points, "the arrow's own way");
    say(
        &mut scene,
        &mut ids,
        &[erasing("ring around Shopper to Till")],
    );
    assert_eq!(problems(&scene), []);
}

#[test]
fn things_a_ring_would_crowd_in_get_a_ring_each() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[at("Left", "A2"), at("Middle", "C2"), at("Right", "E2")],
    );
    let (_, notes) = say(&mut scene, &mut ids, &[ring(&["Left", "Right"])]);
    assert!(
        notes.iter().any(|n| n.contains("each got its own")),
        "{notes:?}"
    );
    let rings = scene
        .items()
        .iter()
        .filter(|i| i.mark.kind == Kind::Ring)
        .count();
    assert_eq!(rings, 2);
    assert!(
        !problems(&scene).iter().any(|p| p.rule == "ring"),
        "{:?}",
        problems(&scene)
    );
}

#[test]
fn near_means_near() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[at("Ledger", "C2")]);
    // Everything under it is theirs, a long way down.
    theirs(
        &mut scene,
        "p",
        "rectangle",
        Rect::new(300.0, 500.0, 900.0, 900.0),
        "red",
    );
    let note = shaped(Kind::Text, "40 an hour", Some((Side::Below, "Ledger")));
    let (_, notes) = say(&mut scene, &mut ids, &[note]);
    let (near, base) = (
        Rect::of(&mark_of(&scene, "40 an hour")),
        Rect::of(&mark_of(&scene, "Ledger")),
    );
    let apart = (near.centre().0 - base.centre().0).hypot(near.centre().1 - base.centre().1);
    assert!(apart < 450.0, "{apart}");
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("there is no room below")),
        "{notes:?}"
    );
}

fn list(heading: &str, lines: &[&str], place: Option<(Side, &str)>) -> Want {
    want(Wanted::List {
        heading: heading.to_owned(),
        lines: lines.iter().map(|l| (*l).to_owned()).collect(),
        name: None,
        colour: Colour::Plain,
        place: place.map(|(side, of)| Place {
            side,
            of: of.to_owned(),
        }),
    })
}

fn change(target: &str, edit: Edit) -> Want {
    want(Wanted::Line {
        target: target.to_owned(),
        edit,
    })
}

#[test]
fn lists_stand_as_columns_and_change_a_line_at_a_time() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[list("Must", &["post a photo", "follow people"], None)],
    );
    let want_more = list("Should", &["load fast"], Some((Side::RightOf, "Must")));
    say(&mut scene, &mut ids, &[want_more]);
    let (must, should) = (mark_of(&scene, "Must"), mark_of(&scene, "Should"));
    assert_eq!(
        (should.y, should.width),
        (must.y, must.width),
        "two columns alike"
    );
    say(
        &mut scene,
        &mut ids,
        &[change("Must", Edit::Add("stories".to_owned()))],
    );
    say(
        &mut scene,
        &mut ids,
        &[change("Must", Edit::Strike("follow people".to_owned()))],
    );
    let reword = Edit::Reword {
        from: "post a photo".to_owned(),
        to: "post a video".to_owned(),
    };
    say(&mut scene, &mut ids, &[change("Must", reword)]);
    assert_eq!(
        mark_of(&scene, "Must").rows,
        ["• post a video", "~• follow people", "• stories"]
    );
    let (_, notes) = say(
        &mut scene,
        &mut ids,
        &[change("Must", Edit::Strike("fly".to_owned()))],
    );
    assert!(notes.iter().any(|n| n.contains("no line")), "{notes:?}");
    assert_eq!(problems(&scene), []);
}

#[test]
fn an_arrow_goes_through_the_cells_it_is_told_to() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(
        &mut scene,
        &mut ids,
        &[at("Start", "A2"), at("Finish", "E2")],
    );
    let through = want(Wanted::Link {
        kind: Kind::Arrow,
        from: "Start".to_owned(),
        to: "Finish".to_owned(),
        label: String::new(),
        name: None,
        colour: Colour::Plain,
        via: vec!["B4".to_owned(), "D4".to_owned()],
    });
    let (_, notes) = say(&mut scene, &mut ids, &[through]);
    assert!(notes.is_empty(), "{notes:?}");
    let way = path_of(&mark_of(&scene, "Start to Finish"));
    for cell in ["B4", "D4"] {
        let middle = Cells::read(cell).map(|c| c.rect().centre());
        assert!(
            middle.is_some_and(|m| way.iter().any(|p| (p.0 - m.0).hypot(p.1 - m.1) < 2.0)),
            "{cell} in {way:?}"
        );
    }
}

/// Edge to edge, across or down, whichever is wider.
fn between(a: Rect, b: Rect) -> f64 {
    let across = (b.x - a.right()).max(a.x - b.right());
    let down = (b.y - a.bottom()).max(a.y - b.bottom());
    across.max(down)
}

#[test]
fn loose_things_said_in_a_row_keep_the_least_gap() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    let names = ["A", "B", "C", "D", "E", "F", "G", "H", "I"];
    say(&mut scene, &mut ids, &[thing("A", None)]);
    for name in names.iter().skip(1) {
        say(
            &mut scene,
            &mut ids,
            &[thing(name, Some((Side::Below, "A")))],
        );
    }
    let all = names.map(|n| Rect::of(&mark_of(&scene, n)));
    for (i, one) in all.iter().enumerate() {
        for other in all.iter().skip(i.saturating_add(1)) {
            assert!(between(*one, *other) >= SHAPE_GAP, "{one:?} {other:?}");
        }
    }
}

#[test]
fn what_is_said_stands_an_empty_cell_from_a_diagram() {
    let mut scene = Scene::default();
    let mut book = Book::default();
    let plan = crate::domain::talk::Planning {
        reasons: Vec::new(),
        new_diagram_because: None,
        name: "flow".to_owned(),
        text: "flowchart LR\n  a[Phone] --> b[API] --> c[Database]\n".to_owned(),
        title: None,
        place: None,
    };
    assert!(book.plan(&scene, &plan).is_ok());
    let room = book.diagrams.first().and_then(Diagram::room);
    assert!(room.is_some());
    let room = room.unwrap_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0));
    let wants = [
        thing("A", None),
        thing("B", Some((Side::RightOf, "A"))),
        thing("C", Some((Side::Below, "A"))),
        thing("D", None),
    ];
    place(&mut scene, &mut book, 1, "", &wants, numbered());
    fake_page::draw(&mut scene);
    for name in ["A", "B", "C", "D"] {
        let at = Rect::of(&mark_of(&scene, name));
        assert!(
            at.x >= room.right() + CELL.0
                || at.right() <= room.x - CELL.0
                || at.y >= room.bottom() + CELL.1
                || at.bottom() <= room.y - CELL.1,
            "{name} at {at:?}, the diagram at {room:?}"
        );
    }
}

/// Shapes leaving no room near `a` on any side. The first is the one to its right.
fn walls(a: Rect) -> [Rect; 4] {
    [
        Rect::new(a.right() + 100.0, a.y - 600.0, 200.0, 1_300.0),
        Rect::new(a.x - 300.0, a.y - 600.0, 260.0, 1_300.0),
        Rect::new(a.x - 300.0, a.y - 450.0, 800.0, 410.0),
        Rect::new(a.x - 300.0, a.bottom() + 40.0, 800.0, 410.0),
    ]
}

#[test]
fn the_agents_own_things_make_way_for_what_belongs_there() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("A", None)]);
    let a = Rect::of(&mark_of(&scene, "A"));
    let around = walls(a);
    for (name, at) in ["East", "West", "North", "South"].iter().zip(around) {
        let made = mark((*name).to_owned(), Kind::Box, at, name, Colour::Plain);
        scene.draw(Item {
            mark: made,
            name: (*name).to_owned(),
            sentence: 1,
            around: Vec::new(),
            diagram: None,
        });
    }
    fake_page::draw(&mut scene);
    let (_, notes) = say(
        &mut scene,
        &mut ids,
        &[thing("B", Some((Side::RightOf, "A")))],
    );
    let (b, east) = (
        Rect::of(&mark_of(&scene, "B")),
        Rect::of(&mark_of(&scene, "East")),
    );
    assert!(between(a, b) <= NEAR, "{b:?}");
    assert!(between(b, east) >= SHAPE_GAP, "{b:?} {east:?}");
    assert!(
        notes.iter().any(|n| n.starts_with("moved \"East\" along")),
        "{notes:?}"
    );
}

#[test]
fn the_persons_things_never_make_way() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("A", None)]);
    let around = walls(Rect::of(&mark_of(&scene, "A")));
    for (id, at) in ["e", "w", "n", "s"].iter().zip(around) {
        theirs(&mut scene, id, "rectangle", at, "transparent");
    }
    let (_, notes) = say(
        &mut scene,
        &mut ids,
        &[thing("B", Some((Side::RightOf, "A")))],
    );
    let b = Rect::of(&mark_of(&scene, "B"));
    let things = scene.things();
    for wall in around {
        assert!(between(b, wall) >= SHAPE_GAP, "{b:?} {wall:?}");
        assert!(things.iter().any(|t| !t.mine && t.rect == wall));
    }
    assert!(
        notes.iter().any(|n| n.starts_with("there is no room near")),
        "{notes:?}"
    );
}

/// One sentence on a board that has plans, drawn by the page at once.
fn say_on(
    scene: &mut Scene,
    book: &mut Book,
    ids: &mut impl FnMut() -> String,
    wants: &[Want],
) -> Vec<String> {
    let (_, notes) = place(scene, book, 1, "Look at this.", wants, ids);
    fake_page::draw(scene);
    assert!(
        !notes.iter().any(|n| n.contains("nothing called")),
        "{notes:?}"
    );
    notes
}

#[test]
fn what_grows_a_diagram_one_box_at_a_time_stays_with_it() {
    let mut scene = Scene::default();
    let mut book = Book::default();
    let mut ids = numbered();
    let plan = crate::domain::talk::Planning {
        reasons: Vec::new(),
        new_diagram_because: None,
        name: "feed".to_owned(),
        text: "flowchart LR\n  Phone --> Gateway\n  Gateway --> ps[Post service]\n  \
               Gateway --> fs[Feed service]\n  ps --> db[Database]\n  fs --> fc[Feed cache]\n"
            .to_owned(),
        title: None,
        place: None,
    };
    assert!(book.plan(&scene, &plan).is_ok());
    for part in [
        "Phone",
        "Gateway",
        "Post service",
        "Feed service",
        "Database",
        "Feed cache",
    ] {
        let shown = want(Wanted::Show {
            target: part.to_owned(),
            diagram: None,
        });
        say_on(&mut scene, &mut book, &mut ids, &[shown]);
    }
    let asked = [
        (
            "Photo storage S3",
            "C4",
            vec![arrow("Phone", "Photo storage S3", "")],
        ),
        (
            "CDN",
            "A4",
            vec![
                arrow("Phone", "CDN", ""),
                arrow("CDN", "Photo storage S3", ""),
            ],
        ),
        ("Queue", "D1", vec![arrow("Post service", "Queue", "")]),
    ];
    let mut notes = Vec::new();
    for (label, cell, arrows) in asked {
        let mut wants = vec![at(label, cell)];
        wants.extend(arrows);
        notes.extend(say_on(&mut scene, &mut book, &mut ids, &wants));
        let wanted = Cells::read(cell).map(Cells::rect);
        let got = Rect::of(&mark_of(&scene, label));
        assert!(
            wanted.is_some_and(|w| between(w, got) < CELL.0),
            "{label} at {got:?}, asked for {cell}: {notes:?}"
        );
    }
    let workers = thing("Workers", Some((Side::RightOf, "Queue")));
    notes.extend(say_on(&mut scene, &mut book, &mut ids, &[workers]));
    let (queue, workers) = (
        Rect::of(&mark_of(&scene, "Queue")),
        Rect::of(&mark_of(&scene, "Workers")),
    );
    assert!(between(queue, workers) <= NEAR, "{queue:?} {workers:?}");
    assert!(
        !notes.iter().any(|n| n.contains("no room near")),
        "{notes:?}"
    );
    // What joined it is part of its room: a thing on its own keeps a cell from them too.
    say_on(&mut scene, &mut book, &mut ids, &[thing("Aside", None)]);
    let aside = Rect::of(&mark_of(&scene, "Aside"));
    for name in ["Photo storage S3", "CDN", "Queue", "Workers"] {
        let from = Rect::of(&mark_of(&scene, name));
        assert!(between(aside, from) >= CELL.1, "{aside:?} {name} {from:?}");
    }
}

#[test]
fn a_part_of_a_diagram_takes_a_box_right_beside_it() {
    let mut scene = Scene::default();
    let mut book = Book::default();
    let mut ids = numbered();
    let plan = crate::domain::talk::Planning {
        reasons: Vec::new(),
        new_diagram_because: None,
        name: "flow".to_owned(),
        text: "flowchart LR\n  a[Phone] --> b[API]\n".to_owned(),
        title: None,
        place: None,
    };
    assert!(book.plan(&scene, &plan).is_ok());
    for part in ["Phone", "API"] {
        let shown = want(Wanted::Show {
            target: part.to_owned(),
            diagram: None,
        });
        say_on(&mut scene, &mut book, &mut ids, &[shown]);
    }
    let logs = thing("Logs", Some((Side::RightOf, "API")));
    let notes = say_on(&mut scene, &mut book, &mut ids, &[logs]);
    let api = scene.things().into_iter().find(|t| t.name == "API");
    let logs = Rect::of(&mark_of(&scene, "Logs"));
    assert!(
        api.is_some_and(|api| between(api.rect, logs) <= NEAR),
        "{logs:?} {notes:?}"
    );
}

/// As `wanted`, when the person asked for it.
fn asked(wanted: Wanted) -> Want {
    Want {
        they_asked: true,
        ..want(wanted)
    }
}

fn their_box(scene: &mut Scene, id: &str, at: Rect) {
    theirs(scene, id, "rectangle", at, "transparent");
}

fn where_is(scene: &Scene, id: &str) -> Option<Rect> {
    scene
        .things()
        .into_iter()
        .find(|t| t.id == id)
        .map(|t| t.rect)
}

/// The changes of the one stroke a sentence makes on the person's things.
fn changes_of(scene: &Scene, planned: &[Planned]) -> Vec<crate::domain::page::Change> {
    let adjusting: Vec<Vec<crate::domain::page::Change>> = planned
        .iter()
        .filter_map(|p| match scene.act(&p.shape) {
            Some(Act::Adjust { changes, .. }) => Some(changes.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(adjusting.len(), 1, "one step for one sentence");
    adjusting.into_iter().flatten().collect()
}

#[test]
fn what_is_theirs_changes_only_when_they_asked() {
    let mut scene = Scene::default();
    their_box(&mut scene, "p", Rect::new(100.0, 100.0, 200.0, 100.0));
    let unasked = [
        erasing("box 1"),
        want(Wanted::Recolour {
            target: "box 1".to_owned(),
            colour: Colour::Blue,
        }),
    ];
    let (planned, notes) = say(&mut scene, &mut numbered(), &unasked);
    assert_eq!(planned, Vec::new());
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.contains("set they_asked"))
            .count(),
        2
    );
    assert!(where_is(&scene, "p").is_some());
}

#[test]
fn what_one_sentence_asks_of_their_things_is_one_stroke() {
    let mut scene = Scene::default();
    their_box(&mut scene, "p", Rect::new(100.0, 100.0, 200.0, 100.0));
    their_box(&mut scene, "q", Rect::new(100.0, 400.0, 200.0, 100.0));
    let wants = [
        asked(Wanted::Move {
            target: "box 1".to_owned(),
            place: Some(Place {
                side: Side::RightOf,
                of: "box 2".to_owned(),
            }),
            diagram: None,
        }),
        asked(Wanted::Recolour {
            target: "box 1".to_owned(),
            colour: Colour::Blue,
        }),
        asked(Wanted::Erase {
            target: "box 2".to_owned(),
        }),
    ];
    let (planned, notes) = place(&mut scene, &mut Book::default(), 1, "", &wants, numbered());
    let changes = changes_of(&scene, &planned);
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert!(
        changes
            .iter()
            .any(|c| c.id == "p" && c.at.is_some() && c.colour == Some(Colour::Blue))
    );
    assert!(changes.iter().any(|c| c.id == "q" && c.erase));
    assert!(notes.iter().any(|n| n.contains("moved their")), "{notes:?}");
    fake_page::draw(&mut scene);
    assert!(where_is(&scene, "q").is_none());
    assert!(where_is(&scene, "p").is_some_and(|p| p.x > 300.0));
    assert!(scene.things().iter().all(|t| !t.mine), "it stays theirs");
}

#[test]
fn a_stop_leaves_their_things_as_they_were() {
    let mut scene = Scene::default();
    let at = Rect::new(100.0, 100.0, 200.0, 100.0);
    their_box(&mut scene, "p", at);
    let gone = asked(Wanted::Erase {
        target: "box 1".to_owned(),
    });
    place(&mut scene, &mut Book::default(), 7, "", &[gone], numbered());
    assert!(where_is(&scene, "p").is_none(), "planned as wiped");
    assert!(scene.drop_unfinished(|sentence| sentence == 7));
    assert_eq!(where_is(&scene, "p"), Some(at));
    assert_eq!(scene.taken_back(), ["the change to \"box 1\""]);
}

#[test]
fn a_locked_thing_is_left_and_said() {
    let mut scene = Scene::default();
    let made = element(serde_json::json!({
        "id": "p", "type": "rectangle", "version": 1, "locked": true,
        "x": 100, "y": 100, "width": 200, "height": 100,
    }));
    scene.person(made.into_iter().collect(), &[]);
    let gone = asked(Wanted::Erase {
        target: "box 1".to_owned(),
    });
    let (planned, notes) = say(&mut scene, &mut numbered(), &[gone]);
    assert_eq!(planned, Vec::new());
    assert!(notes.iter().any(|n| n.contains("locked")), "{notes:?}");
}

#[test]
fn a_group_moves_as_one() {
    let mut scene = Scene::default();
    for (id, x) in [("p", 100), ("q", 320)] {
        let made = element(serde_json::json!({
            "id": id, "type": "rectangle", "version": 1, "groupIds": ["g"],
            "x": x, "y": 100, "width": 200, "height": 100,
        }));
        scene.person(made.into_iter().collect(), &[]);
    }
    let moved = asked(Wanted::Move {
        target: "box 1".to_owned(),
        place: Some(Place {
            side: Side::At,
            of: "F6".to_owned(),
        }),
        diagram: None,
    });
    say(&mut scene, &mut numbered(), &[moved]);
    let (p, q) = (where_is(&scene, "p"), where_is(&scene, "q"));
    assert!(
        p.zip(q)
            .is_some_and(|(p, q)| (q.x - p.x - 220.0).abs() < 1.0 && p.x > 100.0),
        "{p:?} {q:?}"
    );
}

#[test]
fn tidying_lines_them_up_evens_them_and_keeps_their_order() {
    let mut scene = Scene::default();
    their_box(&mut scene, "a", Rect::new(100.0, 110.0, 160.0, 90.0));
    their_box(&mut scene, "b", Rect::new(330.0, 95.0, 200.0, 100.0));
    their_box(&mut scene, "c", Rect::new(540.0, 130.0, 150.0, 80.0));
    let tidy = asked(Wanted::Tidy {
        targets: vec!["box 3".to_owned(), "box 1".to_owned(), "box 2".to_owned()],
    });
    say(&mut scene, &mut numbered(), &[tidy]);
    let found = ["a", "b", "c"].map(|id| where_is(&scene, id));
    let [Some(a), Some(b), Some(c)] = found else {
        assert!(found.iter().all(Option::is_some));
        return;
    };
    assert_eq!((a.width, a.height), (200.0, 100.0));
    assert_eq!((b.width, c.width), (200.0, 200.0));
    assert_eq!((a.y, b.y), (b.y, c.y), "one row");
    assert_eq!(b.x - a.right(), SHAPE_GAP);
    assert_eq!(c.x - b.right(), SHAPE_GAP);
}

#[test]
fn tidying_ties_their_loose_arrow_to_what_it_points_from_and_to() {
    let mut scene = Scene::default();
    their_box(&mut scene, "a", Rect::new(100.0, 100.0, 160.0, 90.0));
    their_box(&mut scene, "b", Rect::new(420.0, 130.0, 160.0, 90.0));
    let made = element(serde_json::json!({
        "id": "r", "type": "arrow", "version": 1, "x": 270, "y": 150,
        "width": 135, "height": 20, "points": [[0, 0], [135, 20]],
    }));
    scene.person(made.into_iter().collect(), &[]);
    let tidy = asked(Wanted::Tidy {
        targets: vec!["box 1".to_owned(), "box 2".to_owned()],
    });
    let (planned, _) = place(&mut scene, &mut Book::default(), 1, "", &[tidy], numbered());
    let changes = changes_of(&scene, &planned);
    let arrow = changes.iter().find(|c| c.id == "r");
    assert_eq!(
        arrow.and_then(|c| c.ends.clone()),
        Some(["a".to_owned(), "b".to_owned()])
    );
}

/// Where the shape saved to disk, and shown after a reload, says it is.
fn saved_x(scene: &Scene, id: &str) -> Option<f64> {
    let saved = serde_json::to_value(scene.shapes()).ok()?;
    let found = saved.as_array()?.iter().find(|s| s["id"] == id)?;
    found["x"].as_f64()
}

#[test]
fn what_is_saved_follows_a_change_and_its_undo() {
    let mut scene = Scene::default();
    their_box(&mut scene, "p", Rect::new(100.0, 100.0, 200.0, 100.0));
    let moved = asked(Wanted::Move {
        target: "box 1".to_owned(),
        place: Some(Place {
            side: Side::At,
            of: "F6".to_owned(),
        }),
        diagram: None,
    });
    say(&mut scene, &mut numbered(), &[moved]);
    assert!(
        saved_x(&scene, "p").is_some_and(|x| x > 101.0),
        "{:?}",
        saved_x(&scene, "p")
    );
    // Undone on the page, it is reported as anything they do is.
    their_box(&mut scene, "p", Rect::new(100.0, 100.0, 200.0, 100.0));
    assert!(saved_x(&scene, "p").is_some_and(|x| (x - 100.0).abs() < 1.0));
}

#[test]
fn an_undone_change_puts_the_agents_part_back_and_the_plan_goes_on() {
    let mut scene = Scene::default();
    let mut book = Book::default();
    let mut ids = numbered();
    let mut plan = crate::domain::talk::Planning {
        reasons: Vec::new(),
        new_diagram_because: None,
        name: "flow".to_owned(),
        text: "flowchart LR\n  Phone --> API\n".to_owned(),
        title: None,
        place: None,
    };
    assert!(book.plan(&scene, &plan).is_ok());
    for part in ["Phone", "API"] {
        let shown = want(Wanted::Show {
            target: part.to_owned(),
            diagram: None,
        });
        say_on(&mut scene, &mut book, &mut ids, &[shown]);
    }
    their_box(&mut scene, "p", Rect::new(120.0, 900.0, 200.0, 100.0));
    say_on(
        &mut scene,
        &mut book,
        &mut ids,
        &[arrow("API", "box 1", "")],
    );
    let marks =
        |scene: &Scene| -> Vec<Mark> { scene.items().iter().map(|i| i.mark.clone()).collect() };
    let before = marks(&scene);
    let moved = asked(Wanted::Move {
        target: "box 1".to_owned(),
        place: Some(Place {
            side: Side::At,
            of: "F6".to_owned(),
        }),
        diagram: None,
    });
    let (planned, _) = place(&mut scene, &mut book, 2, "", &[moved], &mut ids);
    fake_page::draw(&mut scene);
    assert_ne!(marks(&scene), before, "the arrow went with it");
    let step = planned.first().map(|p| p.shape.clone()).unwrap_or_default();
    let undone = [crate::domain::page::Stepped {
        step: step.clone(),
        back: true,
    }];
    let restored = scene.stepped(&undone);
    assert_ne!(restored, []);
    for (shape, mark) in restored {
        book.moved_to(&shape, &mark);
    }
    assert_eq!(marks(&scene), before);
    let redone = scene.stepped(&[crate::domain::page::Stepped { step, back: false }]);
    assert_ne!(redone, []);
    assert_ne!(marks(&scene), before);
    scene.stepped(&undone);
    plan.text.push_str("  API --> Database\n");
    let changed = book.plan(&scene, &plan);
    assert!(changed.is_ok_and(|s| s.problems.iter().all(|p| p.starts_with("mild:"))));
}

#[test]
fn tidied_things_with_a_loose_arrow_between_them_leave_it_room_for_its_words() {
    for (words, least) in [
        ("", spots::GAP_X),
        ("asks for every post", 19.0_f64.mul_add(11.0, 36.0)),
    ] {
        let mut scene = Scene::default();
        their_box(&mut scene, "a", Rect::new(100.0, 100.0, 160.0, 90.0));
        their_box(&mut scene, "b", Rect::new(300.0, 110.0, 160.0, 90.0));
        let mut made = vec![serde_json::json!({
            "id": "r", "type": "arrow", "version": 1, "x": 265, "y": 145,
            "width": 30, "height": 5, "points": [[0, 0], [30, 5]],
        })];
        if !words.is_empty() {
            made.push(serde_json::json!({
                "id": "rt", "type": "text", "version": 1, "containerId": "r", "text": words,
                "x": 270, "y": 135, "width": 200, "height": 25,
            }));
        }
        scene.person(made.into_iter().filter_map(element).collect(), &[]);
        let tidy = asked(Wanted::Tidy {
            targets: vec!["box 1".to_owned(), "box 2".to_owned()],
        });
        say(&mut scene, &mut numbered(), &[tidy]);
        let apart = where_is(&scene, "a")
            .zip(where_is(&scene, "b"))
            .map(|(a, b)| b.x - a.right());
        assert_eq!(apart, Some(least), "{words:?}");
    }
}

/// One sentence as a call would say it: what its reply says of how it came out.
fn replied(
    scene: &mut Scene,
    ids: &mut impl FnMut() -> String,
    text: &str,
    wants: &[Want],
) -> Vec<String> {
    let before = Before::of(scene);
    let (_, mut notes) = place(scene, &mut Book::default(), 1, text, wants, ids);
    before.outcome(scene, wants, &mut notes);
    fake_page::draw(scene);
    notes
}

fn faults(notes: &[String]) -> Vec<&str> {
    notes
        .iter()
        .filter(|note| note.starts_with("fyi: "))
        .map(String::as_str)
        .collect()
}

fn listing(name: &str) -> Want {
    want(Wanted::List {
        heading: name.to_owned(),
        lines: vec!["one".to_owned()],
        name: None,
        colour: Colour::Plain,
        place: None,
    })
}

fn adding(target: &str) -> Want {
    want(Wanted::Line {
        target: target.to_owned(),
        edit: Edit::Add("two".to_owned()),
    })
}

/// Boxes of theirs side by side, just under a list of the agent's, where its next line goes.
fn theirs_under(scene: &mut Scene, list: &str, boxes: u32) {
    let under = Rect::of(&mark_of(scene, list));
    let wide = under.width / f64::from(boxes);
    for n in 0..boxes {
        let at = Rect::new(
            wide.mul_add(f64::from(n), under.x),
            under.bottom() + 5.0,
            wide - 8.0,
            60.0,
        );
        theirs(scene, &format!("p{n}"), "rectangle", at, "#ffc9c9");
    }
}

/// A list that got longer where it stands, whatever is under it. An edit makes room for itself,
/// so this stands for anything else that leaves one thing on another.
fn lengthened(scene: &mut Scene, list: &str) -> Vec<String> {
    let before = Before::of(scene);
    let mut mark = mark_of(scene, list);
    mark.height = mark.height.saturating_add(40);
    scene.change("longer".to_owned(), 1, mark, Vec::new());
    let mut notes = Vec::new();
    before.outcome(scene, &[adding(list)], &mut notes);
    fake_page::draw(scene);
    notes
}

#[test]
fn a_new_overlap_with_their_drawing_is_told_once() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    replied(&mut scene, &mut ids, "A list.", &[listing("Pros")]);
    theirs_under(&mut scene, "Pros", 1);
    let notes = lengthened(&mut scene, "Pros");
    let found = faults(&notes);
    assert_eq!(found.len(), 1, "{notes:?}");
    assert!(
        found.iter().all(|note| note.contains("your \"Pros\"")
            && note.contains("their \"")
            && note.contains("if you don't mean it, move \"Pros\"")),
        "{notes:?}"
    );
    let next = replied(
        &mut scene,
        &mut ids,
        "A cache.",
        &[thing("Cache", Some((Side::LeftOf, "Pros")))],
    );
    assert_eq!(faults(&next), Vec::<&str>::new(), "{next:?}");
}

#[test]
fn only_the_worst_three_faults_are_told_and_the_rest_counted() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    replied(&mut scene, &mut ids, "A list.", &[listing("Pros")]);
    theirs_under(&mut scene, "Pros", 5);
    let notes = lengthened(&mut scene, "Pros");
    let found = faults(&notes);
    assert_eq!(found.len(), 4, "{notes:?}");
    assert_eq!(
        found.last(),
        Some(&"fyi: and 2 more; look shows them"),
        "{notes:?}"
    );
}

#[test]
fn a_move_that_lands_on_something_is_told() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    replied(&mut scene, &mut ids, "A cache.", &[thing("Cache", None)]);
    let wall = Rect::new(2_000.0, -3_000.0, 9_000.0, 9_000.0);
    theirs(&mut scene, "wall", "rectangle", wall, "#ffc9c9");
    let to = |cell: &str| {
        want(Wanted::Move {
            target: "Cache".to_owned(),
            place: Some(Place {
                side: Side::At,
                of: cell.to_owned(),
            }),
            diagram: None,
        })
    };
    let notes = replied(&mut scene, &mut ids, "", &[to("Z5")]);
    assert_eq!(faults(&notes).len(), 1, "{notes:?}");
    assert!(
        notes.iter().any(|n| n.starts_with("cells: \"Cache\" Z5")),
        "{notes:?}"
    );
    // A move meant to put it right that doesn't is told too, though the fault is an old one.
    let notes = replied(&mut scene, &mut ids, "", &[to("Z4")]);
    assert_eq!(faults(&notes).len(), 1, "{notes:?}");
}

#[test]
fn overlaps_that_are_meant_are_not_told() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    let frame = Rect::new(-200.0, -200.0, 2_000.0, 1_500.0);
    theirs(&mut scene, "frame", "rectangle", frame, "transparent");
    let first = replied(
        &mut scene,
        &mut ids,
        "A service with a worker in it.",
        &[
            thing("Service", None),
            thing("Worker", Some((Side::Inside, "Service"))),
        ],
    );
    let second = replied(&mut scene, &mut ids, "That one.", &[ring(&["Worker"])]);
    for notes in [first, second] {
        assert_eq!(faults(&notes), Vec::<&str>::new(), "{notes:?}");
    }
}

#[test]
fn a_stop_names_what_a_move_to_make_room_had_taken() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("A", None)]);
    let a = Rect::of(&mark_of(&scene, "A"));
    for (name, at) in ["East", "West", "North", "South"].iter().zip(walls(a)) {
        let made = mark((*name).to_owned(), Kind::Box, at, name, Colour::Plain);
        scene.draw(Item {
            mark: made,
            name: (*name).to_owned(),
            sentence: 1,
            around: Vec::new(),
            diagram: None,
        });
    }
    fake_page::draw(&mut scene);
    let new = [thing("B", Some((Side::RightOf, "A")))];
    let (_, notes) = place(&mut scene, &mut Book::default(), 2, "", &new, &mut ids);
    assert!(
        notes.iter().any(|n| n.starts_with("moved \"East\"")),
        "{notes:?}"
    );
    scene.drop_unfinished(|n| n == 2);
    let gone = scene.taken_back();
    assert!(
        gone.contains(&"the move of \"East\"".to_owned()),
        "{gone:?}"
    );
}

#[test]
fn what_the_app_moved_unasked_is_told_as_such() {
    let mut scene = Scene::default();
    let mut ids = numbered();
    say(&mut scene, &mut ids, &[thing("A", None), thing("B", None)]);
    let before = Before::of(&scene);
    let moved = mark_of(&scene, "B").shifted(0, 600);
    scene.change("glide".to_owned(), 2, moved, Vec::new());
    let mut notes = Vec::new();
    before.outcome(&scene, &[], &mut notes);
    assert!(
        notes.len() == 1
            && notes
                .iter()
                .all(|n| n.starts_with("the app also moved \"B\" ")),
        "{notes:?}"
    );
}

mod call;
mod hard;
mod map;
mod room;

mod placed;
mod stub;

mod one_diagram;

mod loose;

mod silent_show;

mod crowded;
mod recheck;
