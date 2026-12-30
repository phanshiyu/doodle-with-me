//! Scores seeing: drawings made by a script, neat and messy, each with what it really is. Run by
//! `scripts/eval seeing`. Odd seeds are held out.

use std::io::Write;
use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use crate::domain::page::{Colour, Kind};
use crate::domain::talk::tokens;
use fake_page::element;

/// Numbers that look random and are the same every run.
struct Dice(u64);

impl Dice {
    /// Between -1 and 1.
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let n = u32::try_from(self.0 >> 40).unwrap_or(0);
        f64::from(n) / f64::from(1_u32 << 23) - 1.0
    }
}

type Stroke = Vec<(f64, f64)>;

/// A stroke through these corners as a hand draws it, shaking by up to `shake` pixels.
fn drawn(corners: &[(f64, f64)], shake: f64, dice: &mut Dice) -> Stroke {
    let mut points = Vec::new();
    for pair in corners.windows(2) {
        let [a, b] = pair else { continue };
        for i in 0..8_u32 {
            let t = f64::from(i) / 8.0;
            points.push((
                dice.roll().mul_add(shake, (b.0 - a.0).mul_add(t, a.0)),
                dice.roll().mul_add(shake, (b.1 - a.1).mul_add(t, a.1)),
            ));
        }
    }
    points.extend(corners.last().copied());
    points
}

fn ring(cx: f64, cy: f64, rx: f64, ry: f64, shake: f64, dice: &mut Dice) -> Stroke {
    let start = dice.roll() * std::f64::consts::PI;
    (0..=36_u32)
        .map(|i| {
            let angle = (f64::from(i) / 36.0 * std::f64::consts::TAU).mul_add(1.04, start);
            (
                dice.roll().mul_add(shake, rx.mul_add(angle.cos(), cx)),
                dice.roll().mul_add(shake, ry.mul_add(angle.sin(), cy)),
            )
        })
        .collect()
}

/// Little loops and zigzags in a row, like writing.
fn writing(x: f64, y: f64, shake: f64, dice: &mut Dice) -> Vec<Stroke> {
    (0..4_u32)
        .map(|letter| {
            let left = f64::from(letter).mul_add(22.0, x);
            let corners = [
                (left, y + 24.0),
                (left + 6.0, y),
                (left + 12.0, y + 24.0),
                (left + 16.0, y + 8.0),
            ];
            drawn(&corners, shake, dice)
        })
        .collect()
}

/// Where the queue is on the board: API and Queue in a row, Cache under them.
const QUEUE: (f64, f64) = (690.0, 305.0);

struct Case {
    name: &'static str,
    strokes: fn(f64, &mut Dice) -> Vec<Stroke>,
    /// What should be said, without the guess mark; or a drawing, when nothing more should be
    /// claimed.
    truth: &'static str,
}

const UNSURE: &str = "made a drawing by hand";

const CASES: &[Case] = &[
    Case {
        name: "circle round two boxes",
        truth: "drew a circle around your \"API\" and your \"Queue\"",
        strokes: |s, d| vec![ring(540.0, 305.0, 300.0, 110.0, s, d)],
    },
    Case {
        name: "circle round one box",
        truth: "drew a circle around your \"Queue\"",
        strokes: |s, d| vec![ring(QUEUE.0, QUEUE.1, 140.0, 85.0, s, d)],
    },
    Case {
        name: "arrow in one stroke",
        truth: "drew an arrow from your \"API\" to your \"Cache\"",
        strokes: |s, d| {
            vec![drawn(
                &[(390.0, 362.0), (500.0, 495.0), (478.0, 488.0)],
                s,
                d,
            )]
        },
    },
    Case {
        name: "arrow with its head doubled back",
        truth: "drew an arrow from your \"API\" to your \"Cache\"",
        strokes: |s, d| {
            let tip = (500.0, 495.0);
            vec![drawn(
                &[(390.0, 362.0), tip, (478.0, 488.0), tip, (498.0, 470.0)],
                s,
                d,
            )]
        },
    },
    Case {
        name: "arrow with its head apart",
        truth: "drew an arrow from your \"API\" to your \"Cache\"",
        strokes: |s, d| {
            vec![
                drawn(&[(390.0, 362.0), (500.0, 495.0)], s, d),
                drawn(&[(478.0, 488.0), (500.0, 495.0), (498.0, 470.0)], s, d),
            ]
        },
    },
    Case {
        name: "cross over a box",
        truth: "crossed out your \"Queue\"",
        strokes: |s, d| {
            vec![
                drawn(&[(610.0, 265.0), (770.0, 345.0)], s, d),
                drawn(&[(770.0, 265.0), (610.0, 345.0)], s, d),
            ]
        },
    },
    Case {
        name: "line under a box",
        truth: "underlined your \"API\"",
        strokes: |s, d| vec![drawn(&[(310.0, 362.0), (470.0, 364.0)], s, d)],
    },
    Case {
        name: "handwriting beside a box",
        truth: UNSURE,
        strokes: |s, d| writing(805.0, 295.0, s, d),
    },
    Case {
        name: "a sketch of a phone",
        truth: UNSURE,
        strokes: |s, d| {
            vec![
                drawn(
                    &[
                        (900.0, 420.0),
                        (1_000.0, 420.0),
                        (1_000.0, 620.0),
                        (900.0, 620.0),
                        (900.0, 420.0),
                    ],
                    s,
                    d,
                ),
                drawn(&[(915.0, 440.0), (985.0, 440.0)], s, d),
                drawn(&[(935.0, 600.0), (965.0, 600.0)], s, d),
            ]
        },
    },
    Case {
        name: "a meaningless scribble",
        truth: UNSURE,
        strokes: |s, d| {
            let zigzag: Vec<(f64, f64)> = (0..14_u32)
                .map(|i| {
                    (
                        f64::from(i).mul_add(9.0, 850.0),
                        if i % 2 == 0 { 480.0 } else { 530.0 },
                    )
                })
                .collect();
            vec![drawn(&zigzag, s, d)]
        },
    },
];

fn board() -> Scene {
    let mut scene = Scene::default();
    for (shape, label, x, y) in [
        ("s1", "API", 300, 260),
        ("s2", "Queue", 600, 260),
        ("s3", "Cache", 450, 500),
    ] {
        scene.draw(Item {
            mark: Mark {
                shape: shape.to_owned(),
                kind: Kind::Box,
                x,
                y,
                width: 180,
                height: 90,
                label: label.to_owned(),
                colour: Colour::Blue,
                ..Mark::new(Kind::Box, Colour::Blue)
            },
            name: label.to_owned(),
            sentence: 1,
            around: Vec::new(),
            diagram: None,
        });
    }
    fake_page::draw(&mut scene);
    scene
}

fn freehand(id: usize, stroke: &Stroke) -> Value {
    let (x, y) = stroke.first().copied().unwrap_or_default();
    let points: Vec<[f64; 2]> = stroke.iter().map(|(a, b)| [a - x, b - y]).collect();
    json!({ "id": format!("f{id}"), "type": "freedraw", "version": 1, "x": x, "y": y, "points": points })
}

#[derive(Default, Clone, Copy)]
struct Tally {
    right: u32,
    wrong: u32,
    unsure: u32,
    of: u32,
}

impl Tally {
    fn add(&mut self, truth: &str, lines: &[String]) {
        self.of = self.of.saturating_add(1);
        let said: Vec<&str> = lines
            .iter()
            .map(|l| l.trim_end_matches(" (guess)"))
            .collect();
        let claims = said.iter().filter(|l| !l.starts_with(UNSURE)).count();
        let is_right = if truth == UNSURE {
            claims == 0 && !said.is_empty()
        } else {
            said == [truth]
        };
        if is_right {
            self.right = self.right.saturating_add(1);
        } else if claims == 0 && !said.is_empty() {
            self.unsure = self.unsure.saturating_add(1);
        } else {
            // A claim that isn't so, or nothing at all.
            self.wrong = self.wrong.saturating_add(1);
        }
    }

    fn line(self) -> String {
        format!(
            "named right {}/{}, guessed wrong {}, said not sure {}",
            self.right, self.of, self.wrong, self.unsure
        )
    }
}

#[test]
fn eval_seeing() {
    let began = Instant::now();
    let (mut practice, mut held, mut neat, mut messy) = (
        Tally::default(),
        Tally::default(),
        Tally::default(),
        Tally::default(),
    );
    let (mut rows, mut worst) = (Vec::new(), Vec::new());
    let (mut said, mut tellings) = (0_usize, 0_usize);
    let (mut first, mut later) = (0_usize, 0_usize);
    for case in CASES {
        let mut tally = Tally::default();
        for seed in 0..10_u64 {
            for (shake, is_messy) in [(1.0, false), (4.5, true)] {
                let mut dice = Dice(seed.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
                let mut scene = board();
                let made = (case.strokes)(shake, &mut dice)
                    .iter()
                    .enumerate()
                    .filter_map(|(i, stroke)| element(freehand(i, stroke)))
                    .collect();
                scene.person(made, &[]);
                let lines = scene.tell().lines;
                said = said.saturating_add(tokens(&lines.join("\n")));
                let looked = scene.look_tokens(&Plans::default());
                first = first.saturating_add(looked.0);
                later = later.saturating_add(looked.1);
                tellings = tellings.saturating_add(1);
                tally.add(case.truth, &lines);
                if seed % 2 == 0 {
                    &mut practice
                } else {
                    &mut held
                }
                .add(case.truth, &lines);
                if is_messy { &mut messy } else { &mut neat }.add(case.truth, &lines);
                if lines.len() != 1
                    || lines.iter().all(|l| {
                        l.trim_end_matches(" (guess)") != case.truth && case.truth != UNSURE
                    })
                {
                    worst.push(format!(
                        "{} seed {seed}{}: {lines:?}",
                        case.name,
                        if is_messy { " messy" } else { "" }
                    ));
                }
            }
        }
        rows.push((tally.right, format!("{:<28} {}", case.name, tally.line())));
    }
    let millis =
        began.elapsed().as_secs_f64() * 1_000.0 / f64::from(u32::try_from(tellings).unwrap_or(1));
    rows.sort_by_key(|row| row.0);
    worst.truncate(6);
    let rows: Vec<String> = rows.into_iter().map(|row| row.1).collect();
    let report = format!(
        "{}\npractice: {}\nheld out: {}\nneat: {}\nmessy: {}\n{millis:.2} ms and about {} tokens a telling\na look's map after it: {} tokens first, {} with names known\nworst: {}",
        rows.join("\n"),
        practice.line(),
        held.line(),
        neat.line(),
        messy.line(),
        said / tellings.max(1),
        first / tellings.max(1),
        later / tellings.max(1),
        if worst.is_empty() {
            "none".to_owned()
        } else {
            worst.join("\n  ")
        },
    );
    assert!(writeln!(std::io::stdout(), "\n{report}").is_ok());
    // Every reading is right, on both halves; a telling stays quick and small.
    assert_eq!(
        (practice.right, held.right),
        (practice.of, held.of),
        "{report}"
    );
    assert!(millis < 20.0 && said / tellings.max(1) <= 15, "{report}");
}
