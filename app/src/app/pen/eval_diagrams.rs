//! The six tasks of `docs/diagrams.md` as fixed plans, shown two things to a sentence and scored by
//! code. Run `scripts/eval diagrams`. Half are held out: nothing is tuned on them.

use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use crate::app::layout::{self, Book};
use crate::domain::page::{Stroke, ToPage, Word};
use crate::domain::talk::{Planning, Want, Wanted};
use crate::scene::{fake_page, path_of};

mod counts;
mod large;
mod lines;
mod plans;

pub(in crate::app::pen) use plans::{BROWSER, CASES};
use plans::{Case, Step};

/// What one case did.
pub(super) struct Score {
    name: &'static str,
    held_out: bool,
    parts: usize,
    sentences: usize,
    faults: Vec<String>,
    joined: usize,
    of: usize,
    /// How far things that were there went while something else was drawn, at most for one thing.
    moved: f64,
    most_in_a_sentence: usize,
    silence_ms: u64,
    millis: f64,
    tokens: (usize, usize),
}

pub(super) struct Call {
    pub(super) scene: Scene,
    pub(super) book: Book,
    shapes: u64,
    sentence: u64,
    /// Every sentence's strokes, as the page would be sent them.
    said: Vec<Value>,
    /// What each reply said was wrong.
    told: Vec<String>,
    /// How much longer the replies are for telling how it came out, in characters.
    longer: usize,
    /// The longest it took to work that out, in milliseconds.
    slowest_ms: f64,
}

impl Call {
    fn new() -> Self {
        Self {
            scene: Scene::default(),
            book: Book::default(),
            shapes: 0,
            sentence: 0,
            said: Vec::new(),
            told: Vec::new(),
            longer: 0,
            slowest_ms: 0.0,
        }
    }

    fn plan(&mut self, name: &str, text: &str) -> Vec<String> {
        let planning = Planning {
            reasons: Vec::new(),
            // Each eval diagram is another design, played on the same board one after the other.
            new_diagram_because: Some("this is another design from the eval".to_owned()),
            name: name.to_owned(),
            text: text.to_owned(),
            title: None,
            place: None,
        };
        // As in a call.
        let set_out = layout::question(text).and_then(layout::tests::elk_now);
        let stock = self.book.take_in(&self.scene, &planning, set_out);
        assert!(stock.is_ok(), "{name}: {stock:?}");
        let stock = stock.unwrap_or_default();
        let unread: Vec<&String> = stock
            .problems
            .iter()
            .filter(|p| p.starts_with("line"))
            .collect();
        assert!(unread.is_empty(), "{name}: {unread:?}");
        // As in a call, the pen takes what has to move there without a word.
        let out = self.book.get(name).and_then(|d| self.book.diagrams.get(d));
        if let Some(target) = out.and_then(|d| d.to_glide(&self.scene, stock.relaid)) {
            let diagram = Some(name.to_owned());
            let settle = Wanted::Move {
                target,
                place: None,
                diagram,
            };
            self.say("", &[want(settle)]);
        }
        // And the agent takes off what the plan no longer has, as it is told to: the board is
        // only as clean as the plan once it has.
        let gone: Vec<Want> = stock
            .gone
            .iter()
            .map(|target| {
                want(Wanted::Erase {
                    target: target.clone(),
                })
            })
            .collect();
        if !gone.is_empty() {
            self.say("Those are no longer part of it.", &gone);
        }
        // What is new to show, then what has to be brought up to the plan.
        [stock.order, stock.changed, stock.moved].concat()
    }

    /// One sentence that draws these, drawn by the page at once. Gives the drawing past the
    /// words.
    fn say(&mut self, text: &str, wants: &[Want]) -> u64 {
        self.sentence = self.sentence.saturating_add(1);
        let started = Instant::now();
        let before = Before::of(&self.scene);
        let mut took = started.elapsed();
        let shapes = &mut self.shapes;
        let (planned, mut notes) = place(
            &mut self.scene,
            &mut self.book,
            self.sentence,
            text,
            wants,
            || {
                *shapes = shapes.saturating_add(1);
                format!("s{shapes}")
            },
        );
        // What a reply was before it told how it came out: the notes and the cells of what was
        // drawn.
        let made: Vec<String> = planned.iter().map(|p| p.shape.clone()).collect();
        let length = |notes: &[String]| notes.iter().map(String::len).sum::<usize>();
        let cells = self.scene.cells_line(&made).map_or(0, |line| line.len());
        let had = length(&notes).saturating_add(cells);
        let started = Instant::now();
        before.outcome(&self.scene, wants, &mut notes);
        took = took.saturating_add(started.elapsed());
        let more = length(&notes).saturating_sub(had);
        self.longer = self.longer.saturating_add(more);
        self.slowest_ms = self.slowest_ms.max(took.as_secs_f64() * 1_000.0);
        self.told
            .extend(notes.into_iter().filter(|note| note.starts_with("fyi: ")));
        // A voice at about three words a second.
        let words: Vec<Word> = text
            .split_whitespace()
            .zip(0_u64..)
            .map(|(word, i)| Word {
                text: word.to_owned(),
                start_ms: i.saturating_mul(330),
                end_ms: i.saturating_mul(330).saturating_add(330),
            })
            .collect();
        let spoken = words.last().map_or(0, |w| w.end_ms);
        let drawn = strokes(&self.scene, &planned, &words);
        let last = drawn.iter().map(end_of).max().unwrap_or(0);
        let message = ToPage::Say {
            sentence: self.sentence,
            text: String::new(),
            rate: 24_000,
            words,
            length_ms: spoken.max(last),
            strokes: drawn,
            kept: false,
        };
        self.said
            .push(serde_json::to_value(&message).unwrap_or_default());
        fake_page::draw(&mut self.scene);
        last.saturating_sub(spoken)
    }
}

const fn end_of(stroke: &Stroke) -> u64 {
    match stroke {
        Stroke::Draw { end_ms, .. }
        | Stroke::Move { end_ms, .. }
        | Stroke::Erase { end_ms, .. }
        | Stroke::Adjust { end_ms, .. } => *end_ms,
    }
}

fn want(wanted: Wanted) -> Want {
    Want {
        they_asked: false,
        wanted,
        on_word: None,
    }
}

fn places(scene: &Scene) -> Vec<(String, Rect)> {
    scene
        .things()
        .into_iter()
        .filter(|t| t.kind.solid() && !t.titled)
        .map(|t| (t.id, t.rect))
        .collect()
}

/// Runs a case the way a call would: plan, then show what the plan lists, two things to a
/// sentence, with whatever the case does by hand in between.
pub(super) fn run(case: &Case) -> (Score, Call) {
    let began = Instant::now();
    let mut call = Call::new();
    let (mut silence, mut most, mut moved) = (0_u64, 0_usize, 0.0_f64);
    let mut one = |call: &mut Call, text: &str, wants: &[Want], steady: bool| {
        let before = places(&call.scene);
        let shown = |call: &Call| call.scene.items().len();
        let had = shown(call);
        let late = call.say(text, wants);
        silence = silence.max(late);
        most = most.max(wants.len().min(shown(call).saturating_sub(had).max(1)));
        if steady {
            let after = places(&call.scene);
            for (id, was) in before {
                if let Some((_, now)) = after.iter().find(|(other, _)| *other == id) {
                    moved = moved.max((now.x - was.x).hypot(now.y - was.y));
                }
            }
        }
    };
    for step in case.steps {
        match step {
            Step::Plan(name, text) => {
                let order = call.plan(name, text);
                let diagram = (*name).to_owned();
                for pair in order.chunks(2) {
                    let wants: Vec<Want> = pair
                        .iter()
                        .map(|target| {
                            want(Wanted::Show {
                                target: target.clone(),
                                diagram: Some(diagram.clone()),
                            })
                        })
                        .collect();
                    let text = format!("Now {} go on the board.", pair.join(" and "));
                    // A change may move what was there; the first showing must not.
                    let fresh = call
                        .book
                        .current()
                        .is_some_and(|d| d.stale(&call.scene).is_empty());
                    one(&mut call, &text, &wants, fresh);
                }
            }
            Step::Draw(text, asks) => {
                let wants: Vec<Want> = asks.iter().map(plans::Ask::want).map(want).collect();
                one(&mut call, text, &wants, true);
            }
        }
    }
    let (things, problems) = (call.scene.things(), call.scene.problems());
    let plans = call.book.plans(&call.scene);
    let tokens = call.scene.look_tokens(&plans);
    let mut faults: Vec<String> = problems.into_iter().map(|p| p.what).collect();
    for diagram in &call.book.diagrams {
        faults.extend(
            diagram
                .hidden(&call.scene)
                .into_iter()
                .map(|name| format!("\"{name}\" was never shown")),
        );
    }
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let joined = case
        .joined
        .iter()
        .filter(|(from, to)| {
            things.iter().any(|t| {
                let named = |id: &Option<String>| {
                    let found = things.iter().find(|t| Some(&t.id) == id.as_ref());
                    found.map(|t| t.name.as_str())
                };
                let [a, b] = &t.ends;
                t.kind.joins()
                    && named(a).is_some_and(|a| same(a, from))
                    && named(b).is_some_and(|b| same(b, to))
            })
        })
        .count();
    let score = Score {
        name: case.name,
        held_out: case.held_out,
        parts: things.len(),
        sentences: usize::try_from(call.sentence).unwrap_or(0),
        faults,
        joined,
        of: case.joined.len(),
        moved,
        most_in_a_sentence: most,
        silence_ms: silence,
        millis: began.elapsed().as_secs_f64() * 1_000.0,
        tokens,
    };
    (score, call)
}

#[test]
fn eval_diagrams() {
    let scores: Vec<Score> = CASES.iter().map(|case| run(case).0).collect();
    let mut lines = vec![
        "case                      half      parts  said  faults  joined  moved_px  most  silence_ms  time_ms  map_first  map_later"
            .to_owned(),
    ];
    for s in &scores {
        lines.push(format!(
            "{:<25} {:<9} {:>5}  {:>4}  {:>6}  {:>2}/{:<3}  {:>8.0}  {:>4}  {:>10}  {:>7.0}  {:>9}  {:>9}",
            s.name,
            if s.held_out { "held out" } else { "practice" },
            s.parts,
            s.sentences,
            s.faults.len(),
            s.joined,
            s.of,
            s.moved,
            s.most_in_a_sentence,
            s.silence_ms,
            s.millis,
            s.tokens.0,
            s.tokens.1
        ));
    }
    for s in &scores {
        for fault in s.faults.iter().take(8) {
            let mut line = String::new();
            assert!(write!(line, "  {}: {fault}", s.name).is_ok());
            lines.push(line);
        }
    }
    let mut out = std::io::stdout();
    assert!(writeln!(out, "\n{}", lines.join("\n")).is_ok());
    // The floor, which is what the scores doc reports: a change that does worse does not go in.
    for (s, case) in scores.iter().zip(CASES) {
        assert!(s.faults.len() <= case.faults, "{}: {:?}", s.name, s.faults);
        assert_eq!(s.joined, s.of, "{}", s.name);
        assert!(s.most_in_a_sentence <= MOST_SHOWN, "{}", s.name);
        assert!(
            s.silence_ms <= case.silence_ms,
            "{}: {} ms of silence",
            s.name,
            s.silence_ms
        );
    }
}

/// A diagram shown a part at a time, or changed, must not be told of faults it doesn't have:
/// parts still to come are no fault of the ones there.
#[test]
fn the_replies_about_clean_boards_report_no_fault() {
    let mut lines = Vec::new();
    let (mut clean, mut told, mut longer, mut sentences) = (0_usize, 0_usize, 0_usize, 0_u64);
    let mut slowest = (0.0_f64, 0_usize, "");
    for case in CASES {
        let (score, call) = run(case);
        let parts = call.scene.items().len();
        if parts > slowest.1 {
            slowest = (call.slowest_ms, parts, case.name);
        }
        if score.faults.is_empty() {
            clean = clean.saturating_add(1);
            told = told.saturating_add(call.told.len());
            longer = longer.saturating_add(call.longer);
            sentences = sentences.saturating_add(call.sentence);
        }
        for note in &call.told {
            lines.push(format!(
                "  {} ({} faults at the end): {note}",
                case.name,
                score.faults.len()
            ));
        }
    }
    let average = u64::try_from(longer)
        .unwrap_or(u64::MAX)
        .checked_div(sentences)
        .unwrap_or(0);
    lines.push(format!(
        "clean boards {clean}, fault notes on them {told}, replies longer by {average} characters \
         on average\nlargest board ({}, {} things): at most {:.1} ms added to a sentence",
        slowest.2, slowest.1, slowest.0
    ));
    let report = lines.join("\n");
    assert!(writeln!(std::io::stdout(), "\n{report}").is_ok());
    assert_eq!(told, 0, "{report}");
}

#[test]
fn after_a_change_the_arrows_on_the_board_go_the_way_the_plan_has_them() {
    // The first case is a plan, shown, and then changed.
    let changed = CASES.first().map(run);
    assert!(changed.is_some());
    let Some((_, call)) = changed else { return };
    let things = call.scene.things();
    for diagram in &call.book.diagrams {
        for piece in diagram.pieces.iter().filter(|p| p.ends.is_some()) {
            let drawn = things
                .iter()
                .find(|t| diagram.shape(&piece.key) == Some(t.id.as_str()));
            let planned = path_of(&piece.mark);
            assert!(
                drawn.is_some_and(|t| t.path.len() == planned.len()
                    && t.path
                        .iter()
                        .zip(&planned)
                        .all(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) < 24.0)),
                "{}: {:?} for {planned:?}",
                piece.name,
                drawn.map(|t| &t.path)
            );
        }
    }
}

/// The map of every board, as told the first time and once the names are known, for a person to
/// read: `cargo test prints_the_maps -- --ignored` writes them to `target/maps`.
#[test]
#[ignore = "writes the maps to target/maps"]
fn prints_the_maps() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/maps");
    assert!(std::fs::create_dir_all(&folder).is_ok());
    for case in CASES.iter().chain(BROWSER) {
        let (_, mut call) = run(case);
        let plans = call.book.plans(&call.scene);
        call.scene.forget_all_names();
        let first = call.scene.map(None, &plans, crate::scene::MOST_LISTED);
        call.scene.told_names(&first);
        let later = call.scene.map(None, &plans, crate::scene::MOST_LISTED);
        let name = case.name.replace(' ', "-").replace(',', "");
        let text = format!("# first\n{}\n\n# later\n{}\n", first.text, later.text);
        assert!(std::fs::write(folder.join(format!("{name}.txt")), text).is_ok());
    }
}

/// The strokes of the browser tests, made by the real pen, one diagram of each kind.
fn fixture() -> String {
    let cases: Vec<Value> = BROWSER
        .iter()
        .map(|case| {
            let (_, call) = run(case);
            json!({ "name": case.name, "say": call.said })
        })
        .collect();
    format!("{}\n", serde_json::to_string(&cases).unwrap_or_default())
}

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../board/e2e/diagrams.json");

#[test]
fn the_browser_tests_draw_what_the_pen_draws() {
    let kept = std::fs::read_to_string(FIXTURE).unwrap_or_default();
    assert!(
        kept == fixture(),
        "board/e2e/diagrams.json is out of date: cargo test writes_the_browser_fixture -- --ignored"
    );
}

#[test]
#[ignore = "writes board/e2e/diagrams.json"]
fn writes_the_browser_fixture() {
    assert!(std::fs::write(FIXTURE, fixture()).is_ok());
}
