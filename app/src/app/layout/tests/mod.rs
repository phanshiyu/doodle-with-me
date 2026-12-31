//! What has to hold of any diagram, over many made at random from a seed, and of the reader
//! whatever it is fed.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::Write as _;
use std::time::Instant;

use super::promises;
use super::*;
use crate::domain::page::Colour;
use crate::domain::talk::Planning;
pub(crate) use crate::infra::elk::now as elk_now;
use crate::scene::{Point, path_of};

mod elk;
mod fold;
pub(crate) mod random;
mod rules;

use random::Random;

pub(super) fn planning(name: &str, text: &str) -> Planning {
    Planning {
        reasons: Vec::new(),
        new_diagram_because: None,
        name: name.to_owned(),
        text: text.to_owned(),
        title: None,
        place: None,
    }
}

/// What a plan found wrong, leaving out its advice.
fn faults(stock: &Stock) -> Vec<&String> {
    stock
        .problems
        .iter()
        .filter(|p| !p.starts_with("mild:"))
        .collect()
}

pub(super) fn planned(text: &str) -> (Book, Stock) {
    let mut book = Book::default();
    let stock = book.plan(&Scene::default(), &planning("d", text));
    assert!(stock.is_ok(), "{stock:?}");
    (book, stock.unwrap_or_default())
}

fn pieces(book: &Book) -> &[Piece] {
    book.diagrams.first().map_or(&[], |d| d.pieces.as_slice())
}

fn piece<'a>(book: &'a Book, name: &str) -> Option<&'a Piece> {
    pieces(book).iter().find(|p| p.name == name)
}

/// Every graph of 5 to 60 parts keeps the rules of `rules`, however it is made.
#[test]
fn random_graphs_hold() {
    let mut broken: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut edges = 0_usize;
    for seed in 0..150_u64 {
        let text = Random::new(seed).flowchart();
        let (book, stock) = planned(&text);
        edges = edges.saturating_add(pieces(&book).iter().filter(|p| p.ends.is_some()).count());
        for (rule, what) in rules::graph(pieces(&book)) {
            broken
                .entry(rule)
                .or_default()
                .push(format!("seed {seed}: {what}"));
        }
        let skipped: Vec<&String> = stock
            .problems
            .iter()
            .filter(|p| p.starts_with("line"))
            .collect();
        assert!(skipped.is_empty(), "seed {seed}: {skipped:?}\n{text}");
    }
    let count = |rule: &str| broken.get(rule).map_or(0, Vec::len);
    let report: Vec<String> = broken
        .iter()
        .map(|(rule, list)| {
            format!(
                "{rule} {}: {:?}",
                list.len(),
                list.iter().take(3).collect::<Vec<_>>()
            )
        })
        .collect();
    assert_eq!(count("overlap"), 0, "{report:#?}");
    assert_eq!(count("holds"), 0, "{report:#?}");
    assert_eq!(count("ends"), 0, "{report:#?}");
    assert_eq!(count("fits"), 0, "{report:#?}");
    assert_eq!(count("through"), 0, "{edges} arrows; {report:#?}");
}

#[test]
fn random_sequences_keep_their_order() {
    for seed in 0..150_u64 {
        let text = Random::new(seed).sequence();
        let (book, stock) = planned(&text);
        assert!(
            !stock.problems.iter().any(|p| p.starts_with("line")),
            "seed {seed}: {:?}\n{text}",
            stock.problems
        );
        let broken = rules::sequence(pieces(&book));
        assert!(broken.is_empty(), "seed {seed}: {broken:?}\n{text}");
    }
}

#[test]
fn random_tables_and_states_hold() {
    for seed in 0..60_u64 {
        for text in [Random::new(seed).tables(), Random::new(seed).states()] {
            let (book, stock) = planned(&text);
            assert!(
                !stock.problems.iter().any(|p| p.starts_with("line")),
                "seed {seed}: {:?}\n{text}",
                stock.problems
            );
            let broken = rules::graph(pieces(&book));
            assert!(broken.is_empty(), "seed {seed}: {broken:?}\n{text}");
        }
    }
}

/// Adding one part to a diagram leaves what is there where it is, unless keeping it there would
/// give a fault of the agent's own (an arrow through a part, parts on each other): then the
/// diagram is laid out afresh, and the answer says so.
#[test]
fn one_more_part_moves_few_others() {
    let mut moved = 0_usize;
    let mut of = 0_usize;
    let mut relaid = 0_usize;
    for seed in 0..80_u64 {
        let text = Random::new(seed).flowchart();
        let (mut book, _) = planned(&text);
        let before: BTreeMap<String, Rect> = pieces(&book)
            .iter()
            .filter(|p| p.ends.is_none() && !p.framing)
            .map(|p| (p.key.clone(), p.rect()))
            .collect();
        let more = format!("{text}\n  extra[\"A new cache\"]\n  n0 --> extra\n");
        let stock = book.plan(&Scene::default(), &planning("d", &more));
        assert!(
            stock
                .as_ref()
                .is_ok_and(|s| s.new.contains(&"A new cache".to_owned())),
            "seed {seed}: {stock:?}"
        );
        let told = stock.is_ok_and(|s| s.relaid);
        let first = moved;
        for (key, was) in &before {
            // An area may grow to take the new part in.
            if key.starts_with("area:") {
                continue;
            }
            of = of.saturating_add(1);
            let now = pieces(&book)
                .iter()
                .find(|p| p.key == *key)
                .map(Piece::rect);
            // A part that grew to take in another arrow keeps its middle, and has not moved.
            let (was, now) = (was.centre(), now.map(Rect::centre));
            if now.is_none_or(|now| (now.0 - was.0).abs() + (now.1 - was.1).abs() > 1.0) {
                moved = moved.saturating_add(1);
            }
        }
        assert!(
            moved == first || told,
            "seed {seed}: parts moved and the answer did not say so"
        );
        relaid += usize::from(moved > first);
        let broken = rules::graph(pieces(&book));
        let lying: Vec<_> = broken
            .iter()
            .filter(|(rule, _)| *rule == "overlap")
            .collect();
        assert!(lying.is_empty(), "seed {seed}: {lying:?}\n{more}");
    }
    // Room of 24 to 32 px between arrows makes a diagram larger, so a few more of the open ones
    // no longer fit a screen and are folded: 9 of 80 against up to 6 before.
    assert!(
        relaid <= 10,
        "{relaid} of 80 diagrams were laid out afresh: {moved} of {of} parts moved"
    );
}

#[test]
fn sixty_parts_are_laid_out_in_time() {
    let mut slowest = 0.0_f64;
    for seed in 0..10_u64 {
        let text = Random::new(seed).flowchart_of(60);
        // The best of three, so that a busy computer doesn't fail it.
        let best = (0..3)
            .map(|_| {
                let began = Instant::now();
                let (book, _) = planned(&text);
                assert!(pieces(&book).len() > 60);
                began.elapsed().as_secs_f64() * 1_000.0
            })
            .fold(f64::MAX, f64::min);
        slowest = slowest.max(best);
    }
    // Unoptimised test builds are far slower than the program people run, most of all in the
    // search for tracks: about twenty times.
    let allowed = if cfg!(debug_assertions) {
        2_000.0
    } else {
        100.0
    };
    assert!(slowest < allowed, "{slowest:.0} ms");
}

/// The reader takes anything: it neither panics nor hangs, and says what it left out.
#[test]
fn the_reader_takes_anything() {
    let seeds: Vec<String> = (0..6_u64)
        .flat_map(|s| {
            [
                Random::new(s).flowchart(),
                Random::new(s).sequence(),
                Random::new(s).tables(),
                Random::new(s).states(),
            ]
        })
        .chain(
            [
                "timeline\n 2010 : Launch : Filters\n section Video\n 2013 : Video",
                "grid\n columns: Pros | Cons\n : fast | costly",
                "quadrantChart\n x-axis Low --> High\n A: [0.2, 0.8]",
                "screen phone\n bar Instagram\n stories a | b\n tabs Home | Me",
            ]
            .map(str::to_owned),
        )
        .collect();
    let scraps = [
        "-->",
        "|",
        "[",
        "]",
        "((",
        "{{",
        "@{",
        ":::",
        "subgraph ",
        "end\n",
        "\n",
        " ",
        "\"",
        ":",
        "%%",
        "---",
        "alt ",
        "else ",
        "}",
        "{",
        "&",
        "->>",
        "||--o{",
        "é",
        "🙂",
        "\u{0}",
        "\t",
        "participant ",
        "Note over ",
        "[*]",
        "shape:",
        ",",
        "..",
        "-.-",
        "<",
        ">",
    ];
    let began = Instant::now();
    let mut random = Random::new(7);
    for round in 0..4_000_usize {
        let base = seeds.get(round % seeds.len()).map_or("", String::as_str);
        let mut chars: Vec<char> = base.chars().take(1_500).collect();
        for _ in 0..random.below(30).saturating_add(1) {
            let at = random.below(chars.len().saturating_add(1));
            match random.below(4) {
                0 if at < chars.len() => {
                    chars.remove(at);
                }
                1 => {
                    let cut = random.below(40).saturating_add(at).min(chars.len());
                    chars.drain(at..cut);
                }
                2 => {
                    let scrap = scraps.get(random.below(scraps.len())).map_or("", |s| *s);
                    chars.splice(at..at, scrap.chars());
                }
                _ => {
                    let scrap = char::from_u32(u32::try_from(random.below(0x2fff)).unwrap_or(65));
                    chars.insert(at, scrap.unwrap_or('?'));
                }
            }
        }
        let text: String = chars.into_iter().collect();
        let (doc, skipped) = read::read(&text);
        let told = skipped.told();
        assert!(told.len() <= 13, "{told:?}");
        // Laying out what it made of it must not fail either.
        if round % 8 == 0 {
            let mut book = Book::default();
            book.plan(&Scene::default(), &planning("d", &text)).ok();
        }
        drop(doc);
    }
    assert!(began.elapsed().as_secs() < 120, "it hangs on something");
}

#[test]
fn the_reader_survives_what_is_made_to_break_it() {
    for hostile in [
        "flowchart LR\n".to_owned() + &"a-->".repeat(5_000),
        "flowchart LR\n".to_owned() + &"subgraph x\n".repeat(400),
        "sequenceDiagram\n".to_owned() + &"alt x\n".repeat(400),
        "x".repeat(100_000),
        "flowchart LR\n a[".to_owned() + &"b".repeat(50_000),
    ] {
        let (_, skipped) = read::read(&hostile);
        assert!(!skipped.told().is_empty(), "nothing said of {hostile:.40}");
    }
}

#[test]
fn unknown_lines_are_told_and_the_rest_works() {
    let (book, stock) = planned("flowchart LR\n  A --> B\n  click A href \"x\"\n  ???\n  B --> C");
    assert_eq!(
        stock.order,
        ["A", "B", "A -> B", "C", "B -> C"],
        "{:?}",
        stock.problems
    );
    assert!(
        stock
            .problems
            .iter()
            .any(|p| p.starts_with("line 3 skipped")),
        "{:?}",
        stock.problems
    );
    assert!(
        stock
            .problems
            .iter()
            .any(|p| p.starts_with("line 4 skipped")),
        "{:?}",
        stock.problems
    );
    assert_eq!(pieces(&book).len(), 6, "five parts and the title");
}

#[test]
fn shapes_colours_and_arrows_are_read() {
    let (book, stock) = planned(
        "flowchart TB\n U@{ shape: person, label: \"User\" } -->|posts a photo| A[API]:::red\n \
         subgraph back [Back end]\n  A -.-> Q[[Jobs]]\n  Q --> D[(Posts)]\n end\n A <--> C{{Cache}}",
    );
    assert!(faults(&stock).is_empty(), "{:?}", stock.problems);
    let form = |name: &str| piece(&book, name).and_then(|p| p.mark.form);
    assert_eq!(form("User"), Some(crate::domain::page::Form::Person));
    assert_eq!(form("Posts"), Some(crate::domain::page::Form::Database));
    assert_eq!(form("Jobs"), Some(crate::domain::page::Form::Queue));
    assert_eq!(form("Cache"), Some(crate::domain::page::Form::Cache));
    assert_eq!(
        piece(&book, "API").map(|p| p.mark.colour),
        Some(Colour::Red)
    );
    assert!(piece(&book, "API -> Jobs").is_some_and(|p| p.mark.dashed));
    assert_eq!(
        piece(&book, "API -> Cache").and_then(|p| p.mark.tail),
        Some(crate::domain::page::Head::Arrow)
    );
    let area = piece(&book, "Back end").map(Piece::rect);
    for name in ["API", "Jobs", "Posts"] {
        let inside = piece(&book, name).map(Piece::rect);
        assert!(
            area.zip(inside).is_some_and(|(a, b)| a.contains(b)),
            "{name}"
        );
    }
}

#[test]
fn a_diagram_reads_back_as_itself() {
    let plans = [
        "flowchart LR\n  A[Start here] -->|go| B[(Store)]\n  subgraph s [Services]\n    C((Hub))\n  end\n  B -.-> C",
        "sequenceDiagram\n  actor P as Person\n  participant S\n  P->>+S: upload\n  alt fine\n    S-->>-P: ok\n  else too big\n    S-->>P: no\n  end\n  Note over P,S: done",
        "erDiagram\n  USER ||--o{ POST : writes\n  USER {\n    uuid id PK\n    string name\n  }",
        "stateDiagram-v2\n  [*] --> Placed\n  Placed --> Paid: pay\n  Paid --> [*]",
        "timeline\n  title Apps\n  2010 : Photos\n  2016 : Stories : Ranked feed",
        "grid\n  columns: Postgres | Cassandra\n  Writes: one primary | many nodes",
        "screen phone\n  bar Instagram\n  stories Ada | Bo\n  image Photo\n  buttons Like | Comment\n  tabs Home | Me",
        "quadrantChart\n  x-axis Easy --> Hard\n  y-axis Low --> High\n  quadrant-1 Plan\n  Cache: [0.2, 0.8]",
    ];
    for plan in plans {
        let (book, stock) = planned(plan);
        assert!(faults(&stock).is_empty(), "{plan}: {:?}", stock.problems);
        let text = book.diagrams.first().map(|d| d.text(&Scene::default()));
        let text = text.unwrap_or_default();
        let (mut again, skipped) = read::read(&text);
        let (mut first, _) = read::read(plan);
        // The order states are first named in may differ; what they are may not.
        for doc in [&mut again, &mut first] {
            if let Body::State(graph) = &mut doc.body {
                graph.nodes.sort_by(|a, b| a.id.cmp(&b.id));
            }
        }
        assert!(skipped.told().is_empty(), "{text}: {:?}", skipped.told());
        assert_eq!(again.body, first.body, "{plan}\n---\n{text}");
    }
}

/// Where an arrow's way starts and ends.
pub(super) fn ends(piece: &Piece) -> Option<(Point, Point)> {
    let way = path_of(&piece.mark);
    way.first().copied().zip(way.last().copied())
}

pub(super) fn note(into: &mut String, what: &str) {
    assert!(writeln!(into, "{what}").is_ok());
}

/// A change as large as they come is laid out without keeping the call waiting.
#[test]
fn a_large_change_does_not_hang() {
    let (mut book, _) = planned(&Random::new(3).flowchart_of(50));
    let mut more = Random::new(4).flowchart_of(100);
    more.push_str("  subgraph full [Full]\n  n0\n  end\n");
    let began = Instant::now();
    assert!(book.plan(&Scene::default(), &planning("d", &more)).is_ok());
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

/// What the person drew is never covered by a diagram, new or changed.
#[test]
fn a_diagram_keeps_off_the_persons_things() {
    for seed in 0..30_u64 {
        let mut scene = Scene::default();
        let drawn = serde_json::from_value(serde_json::json!({
            "id": "theirs", "type": "rectangle", "version": 1,
            "x": 300, "y": 200, "width": 700, "height": 500,
        }));
        scene.person(drawn.into_iter().collect(), &[]);
        let theirs = Rect::new(300.0, 200.0, 700.0, 500.0);
        let text = Random::new(seed).flowchart();
        let mut book = Book::default();
        for plan in [text.clone(), format!("{text}\n  extra[New] --> n0\n")] {
            assert!(book.plan(&scene, &planning("d", &plan)).is_ok());
            for part in pieces(&book).iter().filter(|p| p.ends.is_none()) {
                assert!(
                    part.rect().shared(theirs) <= 0.0,
                    "seed {seed}: {} at {:?}",
                    part.name,
                    part.rect()
                );
            }
        }
    }
}

#[test]
fn a_box_looks_like_what_its_name_says_and_keeps_its_detail_inside() {
    use crate::domain::page::Form;
    let (book, stock) = planned(
        "flowchart LR\n  A[\"Photo storage<br/>S3\"] --> B[Feed cache]\n  C[Upload queue] --> D[Queue worker]\n  E[Postgres] --> F[CDN]",
    );
    assert!(faults(&stock).is_empty(), "{:?}", stock.problems);
    let form = |name: &str| piece(&book, name).map(|p| p.mark.form);
    assert_eq!(form("Photo storage"), Some(Some(Form::Storage)));
    assert_eq!(form("Feed cache"), Some(Some(Form::Cache)));
    assert_eq!(form("Upload queue"), Some(Some(Form::Queue)));
    assert_eq!(form("Queue worker"), Some(None));
    assert_eq!(form("Postgres"), Some(Some(Form::Database)));
    assert_eq!(form("CDN"), Some(Some(Form::Cloud)));
    let label = piece(&book, "Photo storage").map(|p| p.mark.label.clone());
    assert_eq!(label.as_deref(), Some("Photo storage\nS3"));
    let text = book.diagrams.first().map(|d| d.text(&Scene::default()));
    assert!(text.is_some_and(|t| t.contains("Photo storage<br/>S3")));
}

const BALANCED: &str = "flowchart LR\n  lb[Load balancer]\n  subgraph api [API servers]\n    a1[API 1]\n    a2[API 2]\n    a3[API 3]\n  end\n  lb -->|requests| a1\n  lb -->|requests| a2\n  lb -->|requests| a3";
const REPLICATED: &str = "flowchart LR\n  api[API]\n  subgraph db [Posts database]\n    p[(Primary)]\n    r1[(Replica 1)]\n    r2[(Replica 2)]\n  end\n  api -->|writes| p\n  p -->|copies| r1\n  p -->|copies| r2";
const SHARDED: &str = "flowchart LR\n  api[API]\n  subgraph db [Users database]\n    s1[(Shard A to H)]\n    s2[(Shard I to P)]\n    s3[(Q to Z)]\n  end\n  api -->|A to H| s1\n  api -->|I to P| s2\n  api -->|Q to Z| s3";

/// Copies drawn apart are one size, in one straight column, evenly spaced, and the arrows to them
/// fan out without crossing.
#[test]
fn copies_stand_in_one_even_line() {
    for (plan, names) in [
        (BALANCED, ["API 1", "API 2", "API 3"].as_slice()),
        (REPLICATED, &["Replica 1", "Replica 2"]),
        (SHARDED, &["Shard A to H", "Shard I to P", "Q to Z"]),
    ] {
        let (book, stock) = planned(plan);
        assert!(faults(&stock).is_empty(), "{:?}", stock.problems);
        let rects: Vec<Rect> = names
            .iter()
            .filter_map(|n| piece(&book, n).map(Piece::rect))
            .collect();
        assert_eq!(rects.len(), names.len(), "{names:?}");
        let first = rects.first().copied().unwrap_or_default();
        assert!(
            rects
                .iter()
                .all(|r| (r.width, r.height) == (first.width, first.height)
                    && (r.centre().0 - first.centre().0).abs() < 1.0),
            "{rects:?}"
        );
        let gaps: Vec<f64> = rects
            .windows(2)
            .filter_map(|w| match w {
                [a, b] => Some(b.y - a.bottom()),
                _ => None,
            })
            .collect();
        assert!(
            gaps.iter()
                .all(|g| *g > 0.0 && gaps.first().is_some_and(|f| (f - g).abs() < 1.0)),
            "{rects:?}"
        );
        let arrows: Vec<(Point, Point)> = pieces(&book).iter().filter_map(ends).collect();
        for (i, a) in arrows.iter().enumerate() {
            for b in arrows.iter().skip(i.saturating_add(1)) {
                assert!(!crate::scene::cross(*a, *b), "{a:?} crosses {b:?}");
            }
        }
    }
}

#[test]
fn a_new_count_changes_the_badge_and_nothing_else() {
    let plan = |count: &str| {
        format!(
            "flowchart LR\n  lb[Load balancer] -->|requests| api@{{ shape: procs, label: \"API server\", count: {count} }}\n  api -->|reads| db[(Posts)]"
        )
    };
    let (mut book, stock) = planned(&plan("3"));
    assert!(faults(&stock).is_empty(), "{:?}", stock.problems);
    let before: Vec<Rect> = pieces(&book).iter().map(Piece::rect).collect();
    assert!(piece(&book, "API server").is_some_and(|p| p.mark.count.as_deref() == Some("3")));
    let stock = book.plan(&Scene::default(), &planning("d", &plan("10")));
    assert_eq!(stock.map(|s| s.changed), Ok(vec!["API server".to_owned()]));
    let after: Vec<Rect> = pieces(&book).iter().map(Piece::rect).collect();
    assert_eq!(before, after);
    let text = book.diagrams.first().map(|d| d.text(&Scene::default()));
    assert!(text.is_some_and(|t| t.contains("count: 10")));
}

#[test]
fn arrows_that_say_nothing_and_boxes_joined_to_nothing_are_told() {
    let (_, stock) =
        planned("flowchart LR\n  app[App] --> api[API] -->|reads| db[(Posts)]\n  likes[Like]");
    assert!(
        stock
            .problems
            .iter()
            .any(|p| p.starts_with("mild: 1 of 2 arrows say nothing")),
        "{:?}",
        stock.problems
    );
    assert!(
        stock
            .problems
            .iter()
            .any(|p| p.starts_with("\"Like\" is joined to nothing")),
        "{:?}",
        stock.problems
    );
}

/// The path of a request reads one way: each step is further along than the one before.
#[test]
fn the_main_path_keeps_one_direction() {
    let (book, _) = planned(
        "flowchart LR\n  app@{ shape: phone, label: \"App\" } --> lb[Load balancer]\n  lb --> api[API]\n  api --> store[(Photos)]\n  api --> jobs[[Jobs]]\n  jobs --> worker[Resizer]\n  worker --> store\n  store --> cdn[CDN]",
    );
    let at = |name: &str| piece(&book, name).map_or(0.0, |p| p.rect().x);
    let path = [
        "App",
        "Load balancer",
        "API",
        "Jobs",
        "Resizer",
        "Photos",
        "CDN",
    ];
    assert!(
        path.windows(2)
            .all(|w| matches!(w, [a, b] if at(a) < at(b))),
        "{:?}",
        path.map(at)
    );
}

#[test]
fn what_splits_a_database_sits_inside_it() {
    let (book, _) = planned(SHARDED);
    let area = piece(&book, "Users database").map(Piece::rect);
    for name in ["Shard A to H", "Shard I to P", "Q to Z"] {
        let inside = piece(&book, name).map(Piece::rect);
        assert!(
            area.zip(inside).is_some_and(|(a, b)| a.contains(b)),
            "{name}"
        );
    }
}

#[test]
fn words_are_cut_only_past_the_limit_and_said_when_they_are() {
    let long =
        "a user opens the app and sees the newest photos of everyone they follow, ".repeat(2);
    let (book, stock) = planned(&format!("grid\n  columns: What\n  Feed: {long}"));
    assert!(faults(&stock).is_empty(), "{:?}", stock.problems);
    let cell = piece(&book, "Feed / What").map(|p| p.mark.label.replace('\n', " "));
    assert_eq!(cell.as_deref(), Some(long.trim()));
    let (_, stock) = planned(&format!(
        "grid\n  columns: What\n  Feed: {long}{long}THE END"
    ));
    assert!(
        stock
            .problems
            .iter()
            .any(|p| p.contains("don't fit") && p.contains("THE END")),
        "{:?}",
        stock.problems
    );
}

#[test]
fn a_change_of_order_is_laid_out_afresh() {
    let chain =
        |a: &str, b: &str| format!("flowchart LR\n  u[User] -->|asks| {a}\n  {a} -->|then| {b}");
    let (mut book, _) = planned(&chain("a[Gateway]", "b[Auth service]"));
    let stock = book.plan(
        &Scene::default(),
        &planning("d", &chain("b[Auth service]", "a[Gateway]")),
    );
    assert!(stock.is_ok());
    let at = |name: &str| piece(&book, name).map(Piece::rect).unwrap_or_default();
    assert!(at("User").x < at("Auth service").x && at("Auth service").x < at("Gateway").x);
    assert!((at("User").centre().1 - at("Gateway").centre().1).abs() < 1.0);
    for arrow in pieces(&book).iter().filter(|p| p.ends.is_some()) {
        let way = route::straighten(&path_of(&arrow.mark));
        assert_eq!(way.len(), 2, "{} bends", arrow.name);
    }
}

/// A new direction lays the diagram out afresh: parts that stood in a row now stand in a column.
/// Keeping every part where it was would change nothing for the person.
#[test]
fn a_change_of_direction_is_laid_out_afresh() {
    let chain = |way: &str| {
        format!("flowchart {way}\n  U[User] --> G[Gateway]\n  G --> A[Auth]\n  G --> S[Store]")
    };
    let mut book = Book::default();
    assert!(
        book.plan(&Scene::default(), &planning("d", &chain("LR")))
            .is_ok_and(|s| !s.relaid)
    );
    let at = |book: &Book, name: &str| piece(book, name).map(Piece::rect).unwrap_or_default();
    let (user, gateway) = (at(&book, "User"), at(&book, "Gateway"));
    assert!(
        user.x < gateway.x && (user.centre().1 - gateway.centre().1).abs() < 1.0,
        "{user:?} {gateway:?}"
    );
    let stock = book.plan(&Scene::default(), &planning("d", &chain("TB")));
    assert!(stock.as_ref().is_ok_and(|s| s.relaid), "{stock:?}");
    let (user, gateway) = (at(&book, "User"), at(&book, "Gateway"));
    assert!(
        user.y < gateway.y && (user.centre().0 - gateway.centre().0).abs() < 1.0,
        "{user:?} {gateway:?}"
    );
    // The same plan again changes nothing.
    let again = book.plan(&Scene::default(), &planning("d", &chain("TB")));
    assert!(again.is_ok_and(|s| !s.relaid));
}

/// No two parts the layout places are said to be in the same cell.
#[test]
fn every_part_has_cells_of_its_own() {
    for seed in 0..150_u64 {
        let text = Random::new(seed).flowchart();
        let (book, _) = planned(&text);
        let parts: Vec<(&Piece, Cells)> = pieces(&book)
            .iter()
            .filter(|p| p.ends.is_none() && !p.framing && !p.key.starts_with("area:"))
            .map(|p| (p, cells_of(p.rect())))
            .collect();
        for (i, (a, x)) in parts.iter().enumerate() {
            for (b, y) in parts.iter().skip(i.saturating_add(1)) {
                let apart = x.to.column < y.from.column
                    || y.to.column < x.from.column
                    || x.to.row < y.from.row
                    || y.to.row < x.from.row;
                assert!(
                    apart,
                    "seed {seed}: {} {} and {} {}",
                    a.name,
                    x.name(),
                    b.name,
                    y.name()
                );
            }
        }
    }
}

#[test]
fn a_part_can_be_fixed_to_a_cell() {
    let plan = "flowchart LR\n  a[Web] -->|calls| b@{ shape: database, label: \"Store\", at: \"C4:D4\" }\n  b -->|feeds| c[Worker]";
    let (mut book, stock) = planned(plan);
    assert!(faults(&stock).is_empty(), "{:?}", stock.problems);
    assert!(
        stock
            .cells
            .contains(&("Store".to_owned(), "C4:D4".to_owned())),
        "{:?}",
        stock.cells
    );
    let fixed = piece(&book, "Store").map(Piece::rect);
    // It stays there when the plan is changed round it.
    let more = format!("{plan}\n  a -->|reads| d[Cache]");
    let stock = book.plan(&Scene::default(), &planning("d", &more));
    assert!(stock.is_ok());
    assert_eq!(piece(&book, "Store").map(Piece::rect), fixed);
}

#[test]
fn a_plan_says_when_its_arrows_cross() {
    let (_, stock) = planned(
        "flowchart LR\n  a@{ label: \"Alpha\", at: \"A1\" } -->|one| d@{ label: \"Delta\", at: \"C3\" }\n  b@{ label: \"Bravo\", at: \"A3\" } -->|two| c@{ label: \"Charlie\", at: \"C1\" }",
    );
    assert!(
        stock
            .problems
            .iter()
            .any(|p| p.starts_with("mild:") && p.ends_with("cross")),
        "{:?}",
        stock.problems
    );
}

#[test]
fn a_consumer_that_points_at_its_queue_is_told_and_stands_after_it() {
    let (book, stock) = planned(
        "flowchart LR\n subgraph s [Work]\n  P[Producer]\n  Q[[Jobs]]\n  C[Consumer]\n end\n \
         P -->|adds| Q\n C -->|takes jobs| Q",
    );
    assert!(
        stock
            .problems
            .iter()
            .any(|p| p.contains("takes from the queue")),
        "{:?}",
        stock.problems
    );
    let x = |name| piece(&book, name).map(|p| p.rect().x);
    assert!(x("Producer") < x("Jobs"), "{:?}", stock.problems);
    assert!(x("Jobs") < x("Consumer"), "{:?}", stock.problems);
}

#[test]
fn a_change_that_adds_a_lot_is_laid_out_afresh_with_the_title_right_above() {
    let small = "flowchart LR\n title Shop\n subgraph a [Front]\n  W[Web]\n end\n W --> S[Service]";
    let grown = "flowchart LR\n title Shop\n subgraph a [Front]\n  W[Web]\n end\n W --> S[Service]\n \
                 subgraph b [Back]\n  D[(Orders)]\n  Q[[Mail]]\n  M[Mailer]\n end\n S --> D\n \
                 S --> Q\n Q --> M";
    let mut book = Book::default();
    let first = book.plan(&Scene::default(), &planning("d", small));
    assert!(first.is_ok_and(|s| !s.relaid));
    let second = book.plan(&Scene::default(), &planning("d", grown));
    assert!(second.is_ok_and(|s| s.relaid));
    let title = piece(&book, "Shop").map(Piece::extent);
    let rest = pieces(&book)
        .iter()
        .filter(|p| p.key != TITLE_KEY)
        .map(Piece::extent)
        .reduce(Rect::union);
    assert!(
        title.is_some() && rest.is_some(),
        "no title or nothing under it"
    );
    let (title, rest) = (title.unwrap_or_default(), rest.unwrap_or_default());
    let above = rest.y - title.bottom();
    assert!((0.0..=40.0).contains(&above), "{above}");
    assert!((title.x - rest.x).abs() < 1.0, "{title:?} {rest:?}");
}

/// How many of the made-up graphs may break each promise, of every thousand.
const MAY_BREAK: [(&str, usize); 11] = [
    ("shapes", 1),
    ("through", 5),
    ("words", 1),
    ("beside", 1),
    ("line", 5),
    ("crossing", 1),
    ("touching", 1),
    ("edge", 1),
    ("head", 1),
    ("loop", 1),
    ("into", 1),
];

/// Made-up graphs of every kind, small and large and dense, some given counts after they are
/// planned: how many break each promise.
fn promises_over(seeds: u64) {
    let mut broke: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut graphs, mut bad) = (0_usize, 0_usize);
    let mut first: BTreeMap<&str, String> = BTreeMap::new();
    for seed in 0..seeds {
        let mut random = Random::new(seed);
        let small = random.below(10).saturating_add(3);
        let cases = [
            (random.flowchart_of(small), true),
            (random.dense(small), true),
            (random.tables(), false),
            (random.states(), false),
            (random.flowchart_of(small.saturating_mul(3)), true),
        ];
        let many = if seed % 5 == 0 { cases.len() } else { 4 };
        for (text, countable) in cases.into_iter().take(many) {
            let (book, _) = planned(&text);
            let mut all = pieces(&book).to_vec();
            if countable {
                // Counts given after the plan: nothing is laid out again for them.
                for piece in all.iter_mut().filter(|p| p.ends.is_none() && !p.framing) {
                    if !piece.key.starts_with("area:") && random.below(4) == 0 {
                        piece.mark.count = Some("3".to_owned());
                    }
                }
            }
            graphs = graphs.saturating_add(1);
            let found = promises::broken(&all, countable);
            bad = bad.saturating_add(usize::from(!found.is_empty()));
            let mut rules: Vec<&str> = found.iter().map(|b| b.rule).collect();
            rules.sort_unstable();
            rules.dedup();
            for rule in rules {
                let count = broke.entry(rule).or_default();
                *count = count.saturating_add(1);
                let one = found.iter().find(|b| b.rule == rule);
                first
                    .entry(rule)
                    .or_insert_with(|| one.map(|b| b.what.clone()).unwrap_or_default());
            }
        }
    }
    let mut out = std::io::stdout();
    assert!(
        writeln!(
            out,
            "large promises: {bad} of {graphs} graphs break one: {broke:?}"
        )
        .is_ok()
    );
    for (rule, per_thousand) in MAY_BREAK {
        let allowed = graphs.saturating_mul(per_thousand).div_ceil(1_000);
        let found = broke.get(rule).copied().unwrap_or(0);
        assert!(
            found <= allowed,
            "{rule}: {found} of {graphs} graphs, more than {allowed}; first: {:?}",
            first.get(rule)
        );
    }
}

#[test]
fn a_sample_of_graphs_keeps_the_promises() {
    promises_over(60);
}

#[test]
#[ignore = "thousands of graphs: run before a pull request, in release"]
fn thousands_of_graphs_keep_the_promises() {
    promises_over(600);
}

/// Long chains, which are folded to fit a screen: how many break a promise.
fn chains_over(seeds: u64) {
    let mut bad: Vec<String> = Vec::new();
    for seed in 0..seeds {
        let text = Random::new(seed).chain();
        let (book, stock) = planned(&text);
        assert!(
            !stock.problems.iter().any(|p| p.starts_with("line")),
            "seed {seed}: {:?}\n{text}",
            stock.problems
        );
        if let Some(one) = promises::broken(pieces(&book), true).first() {
            bad.push(format!("seed {seed}: {} {}", one.rule, one.what));
        }
    }
    let mut out = std::io::stdout();
    assert!(
        writeln!(
            out,
            "large chains: {} of {seeds} break a promise: {bad:?}",
            bad.len()
        )
        .is_ok()
    );
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn a_sample_of_long_chains_keeps_the_promises() {
    chains_over(60);
}

#[test]
#[ignore = "a thousand long chains: run before a pull request, in release"]
fn a_thousand_long_chains_keep_the_promises() {
    chains_over(1_000);
}

/// A change that joins parts already on the board where no clear way is left says so.
#[test]
fn a_promise_that_parts_on_the_board_keep_from_being_kept_is_named() {
    let before = "flowchart LR\n A[Alpha] --> B[Beta]\n B --> C[Gamma]";
    let after = "flowchart LR\n A[Alpha] --> B[Beta]\n B --> C[Gamma]\n \
                 A -->|a very long account of what goes straight from the first to the last| C";
    let mut book = Book::default();
    let first = book.plan(&Scene::default(), &planning("d", before));
    assert!(first.is_ok_and(|s| s.broke.is_empty()));
    let second = book.plan(&Scene::default(), &planning("d", after));
    let second = second.unwrap_or_default();
    let named = second
        .problems
        .iter()
        .any(|p| p.contains("cluttered or crossed"));
    assert_eq!(named, !second.broke.is_empty(), "{:?}", second.problems);
}

/// The slowest of the made-up graphs of 40 parts, in the program as people run it.
#[test]
#[ignore = "times the slowest layout: run in release"]
fn forty_parts_are_laid_out_fast() {
    let mut slowest = (0.0_f64, 0_u64);
    let mut all = Vec::new();
    for seed in 0..100_u64 {
        let mut random = Random::new(seed);
        let text = if seed % 2 == 0 {
            random.flowchart_of(40)
        } else {
            random.dense(40)
        };
        let began = Instant::now();
        planned(&text);
        let took = began.elapsed().as_secs_f64() * 1_000.0;
        all.push(took);
        if took > slowest.0 {
            slowest = (took, seed);
        }
    }
    all.sort_by(f64::total_cmp);
    let mut out = std::io::stdout();
    assert!(
        writeln!(
            out,
            "large forty parts: middle {:.0} ms, nine in ten under {:.0} ms, slowest {:.0} ms (seed {})",
            all.get(50).copied().unwrap_or(0.0),
            all.get(90).copied().unwrap_or(0.0),
            slowest.0,
            slowest.1
        )
        .is_ok()
    );
}

#[test]
fn a_diagram_stands_an_empty_cell_from_the_next() {
    let mut book = Book::default();
    for name in ["one", "two", "three", "four"] {
        let plan = planning(name, "flowchart LR\n  a[Phone] --> b[API]\n");
        assert!(book.plan(&Scene::default(), &plan).is_ok());
    }
    let rooms: Vec<Rect> = book.diagrams.iter().filter_map(Diagram::room).collect();
    assert_eq!(rooms.len(), 4);
    for (i, one) in rooms.iter().enumerate() {
        for other in rooms.iter().skip(i + 1) {
            assert!(
                other.x >= one.right() + CELL.0
                    || other.right() <= one.x - CELL.0
                    || other.y >= one.bottom() + CELL.1
                    || other.bottom() <= one.y - CELL.1,
                "{one:?} {other:?}"
            );
        }
    }
}

/// 300 graphs of 4 to 35 parts: under 3% may have two arrows closer than 24 px for 40 px or more,
/// or parts lying on each other, and none may be refused. ELK sets them out as in a call, and at
/// most 500 pairs of arrows may cross: ours alone has over 2,000.
#[test]
fn few_random_graphs_have_crowded_arrows() {
    let (mut crowded, mut lying, mut refused) = (0_usize, 0_usize, 0_usize);
    let mut crossed = 0_usize;
    let mut close: Vec<String> = Vec::new();
    for seed in 0..300_u64 {
        let parts = usize::try_from(seed % 32).unwrap_or(0).saturating_add(4);
        let text = Random::new(seed).flowchart_of(parts);
        let mut book = Book::default();
        let set_out = question(&text).and_then(elk_now);
        if let Err(why) = book.take_in(&Scene::default(), &planning("d", &text), set_out) {
            refused = refused.saturating_add(1);
            close.push(format!("seed {seed} refused: {why}"));
            continue;
        }
        let things = sketch(pieces(&book)).things();
        let found = crate::scene::measure(&things);
        crossed = crossed.saturating_add(crossings(&things, &[]).len());
        if found.close_pairs > 0 {
            crowded = crowded.saturating_add(1);
            let which: Vec<String> =
                crate::scene::crowded_with(&sketch(pieces(&book)).things(), 24.0)
                    .iter()
                    .map(|c| {
                        format!(
                            "{} / {} gap {:.0} run {:.0}",
                            c.names[0], c.names[1], c.gap, c.run
                        )
                    })
                    .collect();
            close.push(format!("seed {seed}: {}", which.join("; ")));
        }
        let overlap = rules::graph(pieces(&book))
            .iter()
            .any(|(rule, _)| *rule == "overlap");
        lying = lying.saturating_add(usize::from(overlap));
    }
    assert!(
        writeln!(
            std::io::stdout(),
            "300 random graphs: {crowded} with crowded arrows, {lying} with parts on each other, {refused} refused, {crossed} crossings\n{}",
            close.join("\n")
        )
        .is_ok()
    );
    assert_eq!(refused, 0, "plans refused");
    assert!(crossed <= 500, "{crossed} pairs of arrows cross");
    assert!(
        crowded.saturating_add(lying).saturating_mul(100) <= 3 * 300,
        "{crowded} graphs with crowded arrows and {lying} with parts on each other, of 300"
    );
}
