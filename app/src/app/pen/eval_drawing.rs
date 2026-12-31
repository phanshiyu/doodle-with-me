//! Scores drawing: fixed plans, as an agent would send them, against what should be on the board.
//! Run by `scripts/eval drawing`. The held-out cases are never tuned on.

use crate::app::layout::Book;
use std::io::Write;
use std::time::Instant;

use super::*;
use crate::domain::talk::Reason;
use crate::scene::fake_page;

use super::faults::Refused;

/// One thing of a sentence, written short.
#[derive(Clone, Copy)]
enum Ask {
    Box(&'static str, Option<(Side, &'static str)>),
    Arrow(&'static str, &'static str, &'static str),
    Move(&'static str, Side, &'static str),
    Erase(&'static str),
}

struct Case {
    name: &'static str,
    /// Kept apart from the practice half.
    held_out: bool,
    sentences: &'static [(&'static str, &'static [Ask])],
    /// Who should be joined to whom when it is done.
    joined: &'static [(&'static str, &'static str)],
}

use Ask::{Arrow, Box as B, Erase, Move};
use Side::{Below, Inside, LeftOf, RightOf};

const CASES: &[Case] = &[
    Case {
        name: "instagram",
        held_out: false,
        sentences: &[
            (
                "The phone app talks to an API.",
                &[
                    B("Phone app", None),
                    B("API", Some((RightOf, "Phone app"))),
                    Arrow("Phone app", "API", ""),
                ],
            ),
            (
                "Behind it sit services for posts and users.",
                &[
                    B("Post service", Some((RightOf, "API"))),
                    B("User service", Some((Below, "Post service"))),
                    Arrow("API", "Post service", ""),
                ],
            ),
            (
                "Users are looked up there.",
                &[Arrow("API", "User service", "")],
            ),
            (
                "Photos go to storage and out through a CDN.",
                &[
                    B("Storage", Some((RightOf, "Post service"))),
                    B("CDN", Some((Below, "Phone app"))),
                    Arrow("Post service", "Storage", "saves"),
                ],
            ),
            (
                "The CDN reads from storage for the app.",
                &[
                    Arrow("Storage", "CDN", ""),
                    Arrow("CDN", "Phone app", "photos"),
                ],
            ),
            (
                "New posts go on a queue for the feed builder.",
                &[
                    B("Queue", Some((Below, "User service"))),
                    B("Feed builder", Some((RightOf, "Queue"))),
                    Arrow("Queue", "Feed builder", ""),
                ],
            ),
            (
                "The feed is kept in a cache.",
                &[
                    B("Feed cache", Some((Below, "Feed builder"))),
                    Arrow("Feed builder", "Feed cache", "fills"),
                    Arrow("Post service", "Queue", ""),
                ],
            ),
            (
                "The API reads the cache.",
                &[Arrow("API", "Feed cache", "reads")],
            ),
        ],
        joined: &[
            ("Phone app", "API"),
            ("API", "Post service"),
            ("API", "User service"),
            ("Post service", "Storage"),
            ("Storage", "CDN"),
            ("CDN", "Phone app"),
            ("Queue", "Feed builder"),
            ("Feed builder", "Feed cache"),
            ("Post service", "Queue"),
            ("API", "Feed cache"),
        ],
    },
    Case {
        name: "video-upload-in-areas",
        held_out: true,
        sentences: &[
            (
                "Everything of ours is in the cloud.",
                &[
                    B("Cloud", None),
                    B("Upload", Some((Inside, "Cloud"))),
                    B("Encoder", Some((Inside, "Cloud"))),
                ],
            ),
            (
                "Your phone is outside it.",
                &[
                    B("Phone", Some((LeftOf, "Cloud"))),
                    Arrow("Phone", "Upload", "video"),
                ],
            ),
            (
                "Upload hands the file to the encoder.",
                &[Arrow("Upload", "Encoder", "")],
            ),
            (
                "The encoder stores it and a feed picks it up.",
                &[
                    B("Videos", Some((Inside, "Cloud"))),
                    B("Feed", Some((Inside, "Cloud"))),
                    Arrow("Encoder", "Videos", ""),
                ],
            ),
            (
                "The feed reads them.",
                &[
                    Arrow("Videos", "Feed", ""),
                    Arrow("Feed", "Phone", "for you"),
                ],
            ),
        ],
        joined: &[
            ("Phone", "Upload"),
            ("Upload", "Encoder"),
            ("Encoder", "Videos"),
            ("Videos", "Feed"),
            ("Feed", "Phone"),
        ],
    },
    Case {
        name: "order-states",
        held_out: false,
        sentences: &[
            (
                "An order starts new, then it is paid.",
                &[
                    B("New", None),
                    B("Paid", Some((RightOf, "New"))),
                    Arrow("New", "Paid", "pay"),
                ],
            ),
            (
                "Then it ships and arrives.",
                &[
                    B("Shipped", Some((RightOf, "Paid"))),
                    B("Delivered", Some((RightOf, "Shipped"))),
                    Arrow("Paid", "Shipped", ""),
                ],
            ),
            (
                "It can be cancelled or refunded.",
                &[
                    Arrow("Shipped", "Delivered", ""),
                    B("Cancelled", Some((Below, "New"))),
                    Arrow("New", "Cancelled", "cancel"),
                ],
            ),
            (
                "A refund follows payment.",
                &[
                    B("Refunded", Some((Below, "Paid"))),
                    Arrow("Paid", "Refunded", "refund"),
                ],
            ),
        ],
        joined: &[
            ("New", "Paid"),
            ("Paid", "Shipped"),
            ("Shipped", "Delivered"),
            ("New", "Cancelled"),
            ("Paid", "Refunded"),
        ],
    },
    Case {
        name: "small-edits",
        held_out: true,
        sentences: &[
            (
                "An API, a queue and a worker.",
                &[B("API", None), B("Queue", None), B("Worker", None)],
            ),
            (
                "Joined in a line.",
                &[Arrow("API", "Queue", ""), Arrow("Queue", "Worker", "")],
            ),
            (
                "Put a cache under the API.",
                &[B("Cache", Some((Below, "API"))), Arrow("API", "Cache", "")],
            ),
            (
                "The worker moves under the queue.",
                &[Move("Worker", Below, "Queue")],
            ),
            ("And the cache goes.", &[Erase("Cache")]),
        ],
        joined: &[("API", "Queue"), ("Queue", "Worker")],
    },
];

fn want(ask: Ask) -> Want {
    let wanted = match ask {
        B(label, place) => Wanted::Thing {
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
        Arrow(from, to, label) => Wanted::Link {
            kind: Kind::Arrow,
            from: from.to_owned(),
            to: to.to_owned(),
            label: label.to_owned(),
            name: None,
            colour: Colour::Plain,
            via: Vec::new(),
        },
        Move(target, side, of) => Wanted::Move {
            target: target.to_owned(),
            place: Some(Place {
                side,
                of: of.to_owned(),
            }),
            diagram: None,
        },
        Erase(target) => Wanted::Erase {
            target: target.to_owned(),
        },
    };
    Want {
        they_asked: false,
        wanted,
        on_word: None,
    }
}

/// For each case in turn: the longest drawing past the words, and the size of a `look`.
const FLOORS: [(u64, (usize, usize)); 4] = [
    (750, (103, 56)),
    (1_650, (64, 31)),
    (715, (64, 34)),
    (330, (24, 18)),
];

struct Score {
    name: &'static str,
    held_out: bool,
    faults: usize,
    /// Lines too close, on the board a real call leaves: the pen's drawing with what the app puts
    /// right by itself, and what it refuses sent again as told.
    lines: usize,
    /// Sentences the app would refuse for lines too close, as the board stands when each comes.
    refused: usize,
    sentences: usize,
    joined: usize,
    of: usize,
    /// How far things that were already there went when something was added, in pixels.
    moved: f64,
    silence_ms: u64,
    millis: f64,
    tokens: (usize, usize),
}

fn places(scene: &Scene) -> Vec<(String, Rect)> {
    scene
        .things()
        .into_iter()
        .filter(|t| t.kind.solid())
        .map(|t| (t.id, t.rect))
        .collect()
}

fn is_close(why: &Refused) -> bool {
    why.rules
        .iter()
        .all(|(rule, _)| matches!(*rule, "crowded" | "beside" | "round" | "near_words"))
}

/// The case as a real call takes it: what the app puts right by itself is put right, a sentence
/// refused for lines too close is sent again with the one change the app named, and one refused
/// for an older rule with a reason for each pair. The scripts were written for the pen alone, so
/// what still is refused after that is drawn as it always was. Gives how many sentences the app
/// would have refused for lines too close as the board stood, and how many lines too close are on
/// the board at the end.
fn taken(case: &Case) -> (usize, usize) {
    let (mut scene, mut book) = (Scene::default(), Book::default());
    let (mut shapes, mut refused) = (0_u32, 0_usize);
    for (sentence, (text, asks)) in (1_u64..).zip(case.sentences) {
        let wants: Vec<Want> = asks.iter().copied().map(want).collect();
        let mut next = || {
            shapes = shapes.saturating_add(1);
            format!("s{shapes}")
        };
        let first = attempt(
            &mut scene,
            &mut book,
            sentence,
            text,
            &wants,
            &[],
            &mut next,
        );
        if let Err(why) = first {
            let again = if is_close(&why) {
                refused = refused.saturating_add(1);
                why.mends
                    .first()
                    .map(|mend| (mend.apply(&wants), Vec::new()))
            } else {
                let given = why
                    .pairs
                    .iter()
                    .map(|[a, b]| Reason {
                        things: [a.clone(), b.clone()],
                        why: "the script draws it that way".to_owned(),
                    })
                    .collect();
                Some((wants.clone(), given))
            };
            let done = again.and_then(|(changed, given)| {
                attempt(
                    &mut scene, &mut book, sentence, text, &changed, &given, &mut next,
                )
                .ok()
            });
            if done.is_none() {
                place(&mut scene, &mut book, sentence, text, &wants, &mut next);
            }
        }
        fake_page::draw(&mut scene);
    }
    let close = scene
        .problems()
        .iter()
        .filter(|p| matches!(p.rule, "crowded" | "beside" | "round" | "near_words"))
        .count();
    (refused, close)
}

fn run(case: &Case) -> Score {
    let began = Instant::now();
    let mut scene = Scene::default();
    let mut book = Book::default();
    let mut shapes = 0_u32;
    let (mut moved, mut silence) = (0.0_f64, 0_u64);
    for (sentence, (text, asks)) in (1_u64..).zip(case.sentences) {
        let wants: Vec<Want> = asks.iter().copied().map(want).collect();
        let before = places(&scene);
        let (planned, _) = place(&mut scene, &mut book, sentence, text, &wants, || {
            shapes = shapes.saturating_add(1);
            format!("s{shapes}")
        });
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
        let drawn = strokes(&scene, &planned, &words);
        let last = drawn
            .iter()
            .map(|stroke| match stroke {
                Stroke::Draw { end_ms, .. }
                | Stroke::Move { end_ms, .. }
                | Stroke::Erase { end_ms, .. }
                | Stroke::Adjust { end_ms, .. } => *end_ms,
            })
            .max()
            .unwrap_or(0);
        silence = silence.max(last.saturating_sub(spoken));
        fake_page::draw(&mut scene);
        // A move the agent asked for is not a shift it did not expect.
        if !asks.iter().any(|a| matches!(a, Move(..))) {
            let after = places(&scene);
            for (id, was) in before {
                if let Some((_, now)) = after.iter().find(|(other, _)| *other == id) {
                    moved += (now.x - was.x).hypot(now.y - was.y);
                }
            }
        }
    }
    let (things, problems) = (scene.things(), scene.problems());
    let (refused, lines) = taken(case);
    let plans = book.plans(&scene);
    let tokens = scene.look_tokens_without_close_lines(&plans);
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
                t.kind.joins() && named(a) == Some(*from) && named(b) == Some(*to)
            })
        })
        .count();
    Score {
        name: case.name,
        held_out: case.held_out,
        faults: problems
            .iter()
            .filter(|p| !matches!(p.rule, "crowded" | "beside" | "round" | "near_words"))
            .count(),
        lines,
        refused,
        sentences: case.sentences.len(),
        joined,
        of: case.joined.len(),
        moved,
        silence_ms: silence,
        millis: began.elapsed().as_secs_f64() * 1_000.0,
        tokens,
    }
}

#[test]
fn eval_drawing() {
    let scores: Vec<Score> = CASES.iter().map(run).collect();
    let mut out = std::io::stdout();
    let mut lines = vec!["case                     half      faults   lines  refused  joined  moved_px  silence_ms  time_ms  map_first  map_later".to_owned()];
    for s in &scores {
        lines.push(format!(
            "{:<24} {:<9} {:>6}  {:>6}  {:>7}  {:>2}/{:<3}  {:>8.0}  {:>10}  {:>7.1}  {:>9}  {:>9}",
            s.name,
            if s.held_out { "held out" } else { "practice" },
            s.faults,
            s.lines,
            s.refused,
            s.joined,
            s.of,
            s.moved,
            s.silence_ms,
            s.millis,
            s.tokens.0,
            s.tokens.1
        ));
    }
    let mut worst: Vec<&Score> = scores.iter().collect();
    worst.sort_by_key(|s| std::cmp::Reverse((s.of.saturating_sub(s.joined), s.faults)));
    let names: Vec<&str> = worst.iter().take(2).map(|s| s.name).collect();
    lines.push(format!("worst: {}", names.join(", ")));
    assert!(writeln!(out, "\n{}", lines.join("\n")).is_ok());
    // Written before the first run: under 3% of the sentences refused for lines too close, and no
    // line too close left on the board a real call ends with.
    let (refused, sentences) = scores.iter().fold((0_usize, 0_usize), |(r, n), s| {
        (r.saturating_add(s.refused), n.saturating_add(s.sentences))
    });
    assert!(
        refused.saturating_mul(100) < sentences.saturating_mul(3),
        "{refused} of {sentences} sentences were refused for lines too close"
    );
    for s in &scores {
        assert_eq!(s.lines, 0, "{}: lines too close", s.name);
    }
    // The floor, which is what the scores doc reports: a change that does worse does not go in.
    for (s, (silence_ms, tokens)) in scores.iter().zip(FLOORS) {
        assert_eq!((s.faults, s.joined), (0, s.of), "{}", s.name);
        assert!(s.moved < 0.5, "{}: moved {}", s.name, s.moved);
        assert!(
            s.silence_ms <= silence_ms,
            "{}: {} ms of silence",
            s.name,
            s.silence_ms
        );
        assert!(
            s.tokens.0 <= tokens.0 && s.tokens.1 <= tokens.1,
            "{}: {:?} tokens",
            s.name,
            s.tokens
        );
    }
}
