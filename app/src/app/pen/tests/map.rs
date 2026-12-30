//! Whole maps read back: the same things in the same cells, the same ones on each other, every
//! arrow once, and no letter without its name. Over many boards made at random and every board of
//! the diagram evals.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::app::layout::tests::random::Random;
use crate::domain::talk::Planning;
use crate::scene::{MOST_LISTED, Plans, cells_of};

use super::super::eval_diagrams::{BROWSER, CASES, run};

/// What a map says, as text only.
#[derive(Debug, Default)]
struct Read {
    /// Letters that have a name line.
    named: BTreeSet<String>,
    /// Every letter anywhere.
    used: BTreeSet<String>,
    /// The groups of each cell of the grid: the things of a group lie on each other.
    cells: BTreeMap<String, Vec<BTreeSet<String>>>,
    arrows: Vec<(String, String, String)>,
}

fn letter(word: &str) -> bool {
    (1..=2).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_lowercase())
}

impl Read {
    fn refer(&mut self, word: &str) {
        if word != "?" {
            assert!(letter(word), "\"{word}\" is no letter");
            self.used.insert(word.to_owned());
        }
    }

    fn arrow(&mut self, from: &str, mark: &str, to: &str) {
        self.refer(from);
        self.refer(to);
        self.arrows
            .push((from.to_owned(), mark.to_owned(), to.to_owned()));
    }

    /// `a>b>c,d`, `a<>b` or `a-b`.
    fn arrows(&mut self, written: &str) {
        if let Some((a, b)) = written.split_once("<>") {
            self.arrow(a, "<>", b);
        } else if written.contains('>') {
            let mut parts = written.split('>');
            let mut from = parts.next().unwrap_or_default().to_owned();
            for part in parts {
                for to in part.split(',') {
                    self.arrow(&from, ">", to);
                }
                part.clone_into(&mut from);
            }
        } else if let Some((a, b)) = written.split_once('-') {
            self.arrow(a, "-", b);
        } else {
            assert!(written.is_empty(), "no arrow: {written}");
        }
    }

    fn of(map: &str) -> Self {
        let mut read = Self::default();
        let mut columns: Vec<String> = Vec::new();
        for line in map.lines() {
            let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
            if let Some(header) = line.strip_prefix("  ") {
                columns = header.split(' ').map(str::to_owned).collect();
            } else if let Some((_, arrows)) = line.split_once("arrows: ") {
                arrows.split("; ").for_each(|a| read.arrows(a));
            } else if line.starts_with("off:") || line.starts_with("and ") {
                // What `off` says is checked where the faults are.
            } else if !columns.is_empty() && first.parse::<i32>().is_ok() {
                for (column, here) in columns.iter().zip(rest.split(' ')) {
                    if here == "." || here == "~" {
                        continue;
                    }
                    let groups: Vec<BTreeSet<String>> = here
                        .split('&')
                        .map(|g| g.split('+').map(str::to_owned).collect())
                        .collect();
                    groups.iter().flatten().for_each(|l| read.refer(l));
                    read.cells.insert(format!("{column}{first}"), groups);
                }
            } else if letter(first) {
                read.named.insert(first.to_owned());
                read.used.insert(first.to_owned());
            } else if let Some((_, list)) = line.split_once(": ").filter(|_| !line.contains('"')) {
                // `also:`, the groups of a kind, and the list of a diagram.
                let list = list.split(';').next().unwrap_or_default();
                list.split(',').for_each(|l| read.refer(l));
            }
        }
        read
    }
}

/// Whether two things are to be written `a+b`.
fn on(a: Rect, b: Rect) -> bool {
    a.grown(-3.0).shared(b.grown(-3.0)) > 0.0
}

/// Checks one map against the board. `known` are the letters given before it.
fn check_map(scene: &mut Scene, plans: &Plans, known: &mut BTreeSet<String>, what: &str) {
    let mapped = scene.map(None, plans, MOST_LISTED);
    let read = Read::of(&mapped.text);
    scene.told_names(&mapped);
    known.extend(read.named.iter().cloned());
    let what = format!("{what}\n{}", mapped.text);
    let unnamed: Vec<&String> = read.used.difference(known).collect();
    assert!(unnamed.is_empty(), "{what}: no name for {unnamed:?}");

    let things = scene.things();
    assert!(
        things.len() <= MOST_LISTED,
        "{what}: the check wants all of it"
    );
    let by_letter: BTreeMap<&str, Thing> = read
        .used
        .iter()
        .filter_map(|l| Some((l.as_str(), scene.lettered(l)?)))
        .collect();
    assert_eq!(by_letter.len(), read.used.len(), "{what}");
    check_cells(&read, &things, &by_letter, &what);
    check_arrows(&read, &things, &by_letter, &what);
}

fn letter_in<'a>(by_letter: &BTreeMap<&'a str, Thing>, id: &str) -> Option<&'a str> {
    by_letter.iter().find(|(_, t)| t.id == id).map(|(l, _)| *l)
}

/// Every thing is there, each in its cell, and those that lie on each other are written so.
fn check_cells(read: &Read, things: &[Thing], by_letter: &BTreeMap<&str, Thing>, what: &str) {
    for thing in things.iter().filter(|t| !t.kind.joins()) {
        assert!(
            letter_in(by_letter, &thing.id).is_some(),
            "{what}: {} is left out",
            thing.name
        );
    }
    let mut in_grid = BTreeSet::new();
    for (cell, groups) in &read.cells {
        let here: Vec<&Thing> = groups
            .iter()
            .flatten()
            .filter_map(|l| by_letter.get(l.as_str()))
            .collect();
        for thing in &here {
            assert_eq!(&cells_of(thing.rect).from.name(), cell, "{what}");
            assert!(in_grid.insert(thing.id.clone()), "{what}: twice");
        }
        // Those that lie on each other, straight or by way of another, are one group.
        let rect = |l: &String| by_letter.get(l.as_str()).map(|t| t.rect);
        for group in groups {
            let mut joined: BTreeSet<&String> = group.iter().take(1).collect();
            for _ in 0..group.len() {
                for a in group {
                    if joined
                        .iter()
                        .any(|b| rect(a).zip(rect(b)).is_some_and(|(x, y)| on(x, y)))
                    {
                        joined.insert(a);
                    }
                }
            }
            assert_eq!(joined.len(), group.len(), "{what}: not on each other");
        }
        for (i, a) in here.iter().enumerate() {
            for b in here.iter().skip(i.saturating_add(1)) {
                let together = groups.iter().any(|g| {
                    [a, b]
                        .iter()
                        .all(|t| letter_in(by_letter, &t.id).is_some_and(|l| g.contains(l)))
                });
                assert!(together || !on(a.rect, b.rect), "{what}: on each other");
            }
        }
    }
}

/// Each arrow once, between the same two, pointing the same way.
fn check_arrows(read: &Read, things: &[Thing], by_letter: &BTreeMap<&str, Thing>, what: &str) {
    let end = |id: &Option<String>| {
        id.as_deref()
            .filter(|id| things.iter().any(|t| t.id == *id && !t.kind.joins()))
            .map_or_else(
                || "?".to_owned(),
                |id| {
                    letter_in(by_letter, id).map_or_else(|| "unlettered".to_owned(), str::to_owned)
                },
            )
    };
    let mut truth: Vec<(String, String, String)> = things
        .iter()
        .filter(|t| t.kind.joins())
        // A diagram's own lines join nothing and say nothing.
        .filter(|t| t.diagram.is_none() || t.ends.iter().any(Option::is_some) || t.text.is_some())
        .map(|t| {
            let [a, b] = &t.ends;
            match (t.heads.tail, t.heads.head) {
                (true, true) => (end(a), "<>".to_owned(), end(b)),
                (false, true) => (end(a), ">".to_owned(), end(b)),
                (true, false) => (end(b), ">".to_owned(), end(a)),
                (false, false) => (end(a), "-".to_owned(), end(b)),
            }
        })
        .collect();
    let mut told = read.arrows.clone();
    truth.sort();
    told.sort();
    assert_eq!(told, truth, "{what}");
}

/// A first telling, and a later one with the names known.
fn read_back(scene: &mut Scene, plans: &Plans, what: &str) {
    let mut known = BTreeSet::new();
    scene.forget_all_names();
    check_map(scene, plans, &mut known, what);
    check_map(scene, plans, &mut known, what);
}

/// A random flowchart, shown two parts to a sentence, then shoved about.
fn random_board(seed: u64) -> (Scene, Book) {
    let mut dice = Random::new(seed);
    let text = dice.flowchart();
    let (mut scene, mut book, mut ids) = (Scene::default(), Book::default(), numbered());
    let planning = Planning {
        reasons: Vec::new(),
        new_diagram_because: None,
        name: "d".to_owned(),
        text,
        title: None,
        place: None,
    };
    let order = book
        .plan(&scene, &planning)
        .map(|s| s.order)
        .unwrap_or_default();
    for (sentence, pair) in (1_u64..).zip(order.chunks(2)) {
        let wants: Vec<Want> = pair
            .iter()
            .map(|target| {
                want(Wanted::Show {
                    target: target.clone(),
                    diagram: None,
                })
            })
            .collect();
        place(&mut scene, &mut book, sentence, "Here.", &wants, &mut ids);
        fake_page::draw(&mut scene);
    }
    // Shoved on top of each other, out of line, off the grid's start and far away.
    let marks: Vec<Mark> = scene.items().iter().map(|i| i.mark.clone()).collect();
    for _ in 0..dice.below(8) {
        let Some(mut mark) = marks.get(dice.below(marks.len())).cloned() else {
            continue;
        };
        if mark.kind.joins() {
            continue;
        }
        let far = if dice.below(6) == 0 { 2_800 } else { 0 };
        let across = i32::try_from(dice.below(500))
            .unwrap_or(0)
            .saturating_sub(250);
        let down = i32::try_from(dice.below(300))
            .unwrap_or(0)
            .saturating_sub(150);
        mark.x = mark.x.saturating_add(across).saturating_add(far);
        mark.y = mark.y.saturating_add(down).saturating_sub(far);
        scene.change("shove".to_owned(), 999, mark, Vec::new());
        fake_page::draw(&mut scene);
    }
    (scene, book)
}

#[test]
fn maps_of_random_boards_read_back() {
    for seed in 0..80_u64 {
        let (mut scene, book) = random_board(seed);
        let plans = book.plans(&scene);
        read_back(&mut scene, &plans, &format!("seed {seed}"));
    }
}

#[test]
fn maps_of_the_eval_boards_read_back() {
    for case in CASES.iter().chain(BROWSER) {
        let (_, mut call) = run(case);
        let plans = call.book.plans(&call.scene);
        read_back(&mut call.scene, &plans, case.name);
    }
}
