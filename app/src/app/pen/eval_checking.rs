//! Scores the check: tidy boards, where saying anything is a false alarm, and the same boards with
//! one fault planted. Run by `scripts/eval checking`.

use crate::app::layout::Book;
use std::io::Write;
use std::time::Instant;

use super::*;
use crate::domain::talk::Problem;
use crate::scene::fake_page::{self, element};

const BOARDS: u32 = 12;

fn thing(scene: &mut Scene, ids: &mut u32, label: &str, place: Option<(Side, &str)>) {
    let want = Want {
        they_asked: false,
        wanted: Wanted::Thing {
            kind: Kind::Box,
            label: label.to_owned(),
            name: None,
            colour: Colour::Plain,
            count: None,
            place: place.map(|(side, of)| Place {
                side,
                of: of.to_owned(),
            }),
        },
        on_word: None,
    };
    say(scene, ids, want);
}

fn say(scene: &mut Scene, ids: &mut u32, want: Want) {
    place(scene, &mut Book::default(), 1, "", &[want], || {
        *ids = ids.saturating_add(1);
        format!("s{ids}")
    });
    fake_page::draw(scene);
}

fn link(from: &str, to: &str) -> Want {
    Want {
        they_asked: false,
        wanted: Wanted::Link {
            kind: Kind::Arrow,
            from: from.to_owned(),
            to: to.to_owned(),
            label: String::new(),
            name: None,
            colour: Colour::Plain,
            via: Vec::new(),
        },
        on_word: None,
    }
}

/// A tidy board: three in a row joined, and one under the middle. Boards differ in their words.
fn tidy(n: u32) -> (Scene, u32) {
    let mut scene = Scene::default();
    let mut ids = 0;
    let extra = "x".repeat(usize::try_from(n % 6).unwrap_or(0).saturating_mul(3));
    let first = format!("API {extra}");
    let first = first.trim();
    thing(&mut scene, &mut ids, first, None);
    thing(&mut scene, &mut ids, "Queue", Some((Side::RightOf, first)));
    thing(
        &mut scene,
        &mut ids,
        "Worker",
        Some((Side::RightOf, "Queue")),
    );
    thing(&mut scene, &mut ids, "Store", Some((Side::Below, "Queue")));
    say(&mut scene, &mut ids, link(first, "Queue"));
    say(&mut scene, &mut ids, link("Queue", "Worker"));
    say(&mut scene, &mut ids, link("Queue", "Store"));
    (scene, ids)
}

fn mark_of(scene: &Scene, name: &str) -> Option<Mark> {
    scene
        .items()
        .iter()
        .find(|i| i.name == name)
        .map(|i| i.mark.clone())
}

fn theirs(scene: &mut Scene, id: &str, at: Rect, fill: &str) {
    let made = element(serde_json::json!({
        "id": id, "type": "rectangle", "version": 1, "x": at.x, "y": at.y,
        "width": at.width, "height": at.height, "backgroundColor": fill,
    }));
    scene.person(made.into_iter().collect(), &[]);
}

/// Plants one fault and says which rule should find it.
fn plant(scene: &mut Scene, kind: usize) -> &'static str {
    let at = |scene: &Scene, name: &str| {
        mark_of(scene, name).map_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0), |m| Rect::of(&m))
    };
    match kind {
        0 => {
            // A box moved onto another.
            if let (Some(mut mark), under) = (mark_of(scene, "Store"), at(scene, "Worker")) {
                mark.x = pixel(under.x + 30.0);
                mark.y = pixel(under.y + 20.0);
                scene.change("plant".to_owned(), 9, mark, Vec::new());
                fake_page::draw(scene);
            }
            "overlap"
        }
        1 => {
            // A box too narrow for its words.
            if let Some(mut mark) = mark_of(scene, "Worker") {
                mark.width = 40;
                scene.change("plant".to_owned(), 9, mark, Vec::new());
                fake_page::draw(scene);
            }
            "words"
        }
        2 => {
            let shape = mark_of(scene, "Store").map(|m| m.shape).unwrap_or_default();
            scene.person(Vec::new(), &[shape]);
            "loose_end"
        }
        3 => {
            let (a, b) = (at(scene, "Queue"), at(scene, "Worker"));
            let middle = f64::midpoint(a.right(), b.x);
            theirs(
                scene,
                "p",
                Rect::new(middle - 15.0, a.centre().1 - 15.0, 30.0, 30.0),
                "transparent",
            );
            "through"
        }
        4 => {
            theirs(scene, "p", at(scene, "Queue").grown(20.0), "#ffc9c9");
            "overlap"
        }
        _ => {
            let worker = at(scene, "Worker");
            scene.set_view(Rect::new(-500.0, -500.0, worker.x + 500.0, 2_000.0));
            "out_of_view"
        }
    }
}

const PLANTS: [&str; 6] = [
    "box moved onto box",
    "box too narrow",
    "arrow's end erased",
    "shape under an arrow",
    "their box over ours",
    "box out of view",
];

/// Follows a fix of the form `move "A" below "B"`, if it is one.
fn follow(scene: &mut Scene, ids: &mut u32, problem: &Problem) -> bool {
    let parts: Vec<&str> = problem.fix.split('"').collect();
    let (Some("move "), Some(target), Some(way), Some(of)) = (
        parts.first().copied(),
        parts.get(1),
        parts.get(2),
        parts.get(3),
    ) else {
        return false;
    };
    let side = match way.trim() {
        "right_of" => Side::RightOf,
        "left_of" => Side::LeftOf,
        "above" => Side::Above,
        "below" => Side::Below,
        _ => return false,
    };
    let want = Want {
        they_asked: false,
        wanted: Wanted::Move {
            target: (*target).to_owned(),
            place: Some(Place {
                side,
                of: (*of).to_owned(),
            }),
            diagram: None,
        },
        on_word: None,
    };
    say(scene, ids, want);
    true
}

#[test]
fn eval_checking() {
    let (mut alarms, mut good, mut found, mut planted) = (0_u32, 0_u32, 0_u32, 0_u32);
    let (mut followed, mut fixed) = (0_u32, 0_u32);
    let mut worst = Vec::new();
    let began = Instant::now();
    let (mut first, mut later) = (0_usize, 0_usize);
    for n in 0..BOARDS {
        let half = if n % 2 == 0 { "practice" } else { "held out" };
        let (scene, _) = tidy(n);
        good = good.saturating_add(1);
        let problems = scene.problems();
        if !problems.is_empty() {
            alarms = alarms.saturating_add(1);
            worst.push(format!(
                "false alarm on board {n} ({half}): {}",
                problems.first().map_or("", |p| p.what.as_str())
            ));
        }
        for (kind, name) in PLANTS.iter().enumerate() {
            let (mut scene, mut ids) = tidy(n);
            let rule = plant(&mut scene, kind);
            planted = planted.saturating_add(1);
            let problems = scene.problems();
            let looked = scene.look_tokens(&crate::scene::Plans::default());
            first = first.saturating_add(looked.0);
            later = later.saturating_add(looked.1);
            let Some(problem) = problems.iter().find(|p| p.rule == rule) else {
                worst.push(format!("missed: {name} on board {n} ({half})"));
                continue;
            };
            found = found.saturating_add(1);
            if follow(&mut scene, &mut ids, problem) {
                followed = followed.saturating_add(1);
                let same = |p: &Problem| p.rule == problem.rule && p.names == problem.names;
                if scene.problems().iter().any(same) {
                    worst.push(format!(
                        "fix did not work: {name} on board {n} ({half}): {}",
                        problem.fix
                    ));
                } else {
                    fixed = fixed.saturating_add(1);
                }
            }
        }
    }
    let millis = began.elapsed().as_secs_f64() * 1_000.0;
    let boards = usize::try_from(planted.max(1)).unwrap_or(1);
    let (first, later) = (first / boards, later / boards);
    worst.truncate(5);
    let report = format!(
        "faults found {found}/{planted}\nfalse alarms {alarms}/{good}\nmove fixes that worked when followed {fixed}/{followed}\ntime {millis:.0} ms for {} boards\nabout {first} tokens of map for a faulty board, {later} with names known\nworst: {}",
        good.saturating_add(planted),
        if worst.is_empty() {
            "none".to_owned()
        } else {
            worst.join("; ")
        },
    );
    assert!(writeln!(std::io::stdout(), "\n{report}").is_ok());
    assert_eq!(alarms, 0, "{report}");
    assert_eq!(found, planted, "{report}");
    // What the scores doc says: every "move" fix is one that can be followed, and works.
    assert_eq!((fixed, followed), (24, 24), "{report}");
    assert!(
        millis < 20.0 * f64::from(good.saturating_add(planted)),
        "{report}"
    );
}
