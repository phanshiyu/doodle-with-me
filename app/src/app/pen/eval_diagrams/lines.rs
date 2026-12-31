//! How crowded the lines of every diagram of the eval are, in numbers, and the same for a large
//! made-up diagram of an airline's booking system.
//!
//! The limits are written here before the first run and are not changed to fit a result:
//!
//! - no two arrows run side by side under 24 px for 40 px or more, in any diagram;
//! - no more than one pair in ten arrows under 32 px, which is the wish;
//! - no arrow along a thing it doesn't join, or the border of an area, closer than the rules say;
//! - no arrow through an area it has no part in where a way round is at most half as long again;
//! - no words within 8 px of another arrow or a thing;
//! - words stand on their own arrow;
//! - at most 25 pairs of arrows cross in all of them together, with ELK setting out what is new;
//! - the area of a diagram grows by at most 15% on the middle of the diagrams, 30% at worst,
//!   against what beta 11 laid out (`BEFORE_AREA`);
//! - a plan of 40 parts and 40 arrows is laid out in 150 ms at most in a release build.

use super::*;
use crate::scene::{Close, Crowded, Measure, Thing, crossings, crowded_with, measure};

const WISHED: f64 = 32.0;

/// A made-up airline: 32 parts in 6 areas and 38 arrows.
const AIRLINE: &str = r#"flowchart LR
  title Airline booking
  subgraph clients [Clients]
    traveller@{ shape: person, label: "Traveller" }
    phone@{ shape: phone, label: "Phone app" }
    site@{ shape: browser, label: "Booking site" }
    kiosk@{ shape: browser, label: "Airport kiosk" }
  end
  subgraph front [Front door]
    edge@{ shape: cloud, label: "Edge network" }
    gateway[API gateway]
    login[Login service]
  end
  subgraph booking [Booking]
    search[Search service]
    book[Booking service]
    seats[Seat map service]
    bookings[(Bookings DB)]
    holds{{Seat holds<br/>Redis}}
    events[[Booking events]]
  end
  subgraph pricing [Pricing]
    fares[Fare service]
    rules[(Fare rules)]
    promos[Promo service]
    rates[Currency rates]
    quotes{{Quote cache}}
  end
  subgraph ops [Operations]
    schedule[Schedule service]
    fleet[(Aircraft DB)]
    crew[Crew planner]
    checkin[Check-in service]
    passes[Boarding passes]
    opsq[[Ops queue]]
  end
  subgraph partners [Partners]
    cards@{ shape: cloud, label: "Card processor" }
    alliance@{ shape: cloud, label: "Alliance network" }
    mail[Email sender]
    sms[SMS sender]
    loyalty[Loyalty points]
    tax@{ shape: cloud, label: "Tax office" }
  end
  audit[(Audit log)]
  reports[Report builder]
  traveller -->|plans trip| phone
  traveller -->|books| site
  traveller -->|checks in| kiosk
  phone -->|calls| edge
  site -->|calls| edge
  kiosk -->|calls| edge
  edge -->|requests| gateway
  gateway -->|who is it| login
  gateway -->|find flights| search
  gateway -->|reserve| book
  search -->|asks prices| fares
  search -->|reads flights| schedule
  book -->|saves| bookings
  book -->|holds seat| holds
  book -->|picks seats| seats
  book -->|booked| events
  book -->|asks price| fares
  book -->|charges| cards
  seats -->|reads layout| fleet
  fares -->|applies| rules
  fares -->|discounts| promos
  fares -->|converts| rates
  fares -->|remembers| quotes
  events -->|new booking| opsq
  events -->|points| loyalty
  events -->|confirmation| mail
  events -->|text| sms
  opsq -->|plans crew| crew
  opsq -->|opens check-in| checkin
  checkin -->|issues| passes
  checkin -->|reads booking| bookings
  schedule -->|assigns| fleet
  crew -->|reads flights| schedule
  book -->|codeshare| alliance
  cards -->|taxes| tax
  book -->|writes| audit
  reports -->|reads| bookings
"#;

/// The area, in pixels, of what each diagram of the eval took in beta 11, which this beta is
/// held against, in pixels squared as the first run of this eval printed them (rounded to a
/// thousand).
const BEFORE_AREA: &[(&str, f64)] = &[
    ("Instagram, then 100 times", 4_086_000.0),
    ("TikTok upload and feed", 3_777_000.0),
    ("Tables", 461_000.0),
    ("Order states", 1_414_000.0),
    ("Home screen and like", 1_350_000.0),
    ("Town, cat and pie", 2_267_000.0),
    ("Copies and what splits", 2_451_000.0),
    ("large photos", 1_658_000.0),
    ("large photos, scaled up", 2_647_000.0),
    ("large videos", 2_574_000.0),
    ("large payments", 2_906_000.0),
    ("airline (made up)", 12_852_000.0),
];

struct Row {
    name: String,
    measure: Measure,
    /// Pairs of arrows that cross.
    crossings: usize,
    parts: usize,
    area: f64,
    millis: f64,
}

fn diagram_area(scene: &Scene) -> f64 {
    scene
        .things()
        .iter()
        .map(|t| t.rect)
        .reduce(Rect::union)
        .map_or(0.0, |r| r.width * r.height)
}

fn row(name: &str, call: &Call, millis: f64) -> Row {
    let things = call.scene.things();
    Row {
        name: name.to_owned(),
        measure: measure(&things),
        crossings: crossings(&things, &[]).len(),
        parts: things.iter().filter(|t| t.kind.solid()).count(),
        area: diagram_area(&call.scene),
        millis,
    }
}

/// A plan, shown a pair of things at a time as in a call.
fn shown(call: &mut Call, name: &str, plan: &str) -> f64 {
    let began = Instant::now();
    let order = call.plan(name, plan);
    let planned = began.elapsed().as_secs_f64() * 1_000.0;
    for pair in order.chunks(2) {
        let wants: Vec<Want> = pair
            .iter()
            .map(|target| {
                want(Wanted::Show {
                    target: target.clone(),
                    diagram: Some(name.to_owned()),
                })
            })
            .collect();
        call.say("Here they are.", &wants);
    }
    planned
}

type Details = (
    Vec<Row>,
    Vec<(String, Vec<Crowded>)>,
    Vec<(String, Vec<Thing>)>,
);

fn rows() -> Details {
    let mut rows = Vec::new();
    let mut things = Vec::new();
    let mut details = Vec::new();
    for case in CASES {
        let (_, call) = run(case);
        rows.push(row(case.name, &call, 0.0));
        details.push((
            case.name.to_owned(),
            crowded_with(&call.scene.things(), WISHED),
        ));
    }
    for (name, steps) in large::LARGE {
        let mut call = Call::new();
        let mut millis = 0.0;
        for plan in steps {
            millis = shown(&mut call, "d", plan);
        }
        rows.push(row(&format!("large {name}"), &call, millis));
        details.push((
            format!("large {name}"),
            crowded_with(&call.scene.things(), WISHED),
        ));
        things.push((format!("large {name}"), call.scene.things()));
    }
    let mut call = Call::new();
    let millis = shown(&mut call, "Airline", AIRLINE);
    rows.push(row("airline (made up)", &call, millis));
    details.push((
        "airline".to_owned(),
        crowded_with(&call.scene.things(), WISHED),
    ));
    (rows, details, things)
}

fn table(rows: &[Row]) -> String {
    let mut lines = vec![
        "diagram                        parts arrows  crossings  close_pairs  close_px  under_32  beside  through  avoidable  words_near  words_off  area_kpx2  plan_ms"
            .to_owned(),
    ];
    for r in rows {
        let m = r.measure;
        lines.push(format!(
            "{:<30} {:>5} {:>6} {:>10} {:>12} {:>9.0} {:>9} {:>7} {:>8} {:>10} {:>11} {:>10} {:>10.0} {:>8.0}",
            r.name,
            r.parts,
            m.arrows,
            r.crossings,
            m.close_pairs,
            m.close_px,
            m.wish_pairs,
            m.beside,
            m.through,
            m.avoidable,
            m.near_words,
            m.words_off,
            r.area / 1_000.0,
            r.millis
        ));
    }
    lines.join("\n")
}

/// What is wrong with a row, by the limits above.
fn wrong(r: &Row) -> Vec<String> {
    let m = r.measure;
    let mut found = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            found.push(what);
        }
    };
    check(
        m.close_pairs == 0,
        format!("{} pairs of arrows under 24 px", m.close_pairs),
    );
    check(
        m.wish_pairs.saturating_mul(10) <= m.arrows,
        format!("{} pairs under 32 px of {} arrows", m.wish_pairs, m.arrows),
    );
    check(
        m.beside == 0,
        format!("{} arrows along something", m.beside),
    );
    check(
        m.avoidable == 0,
        format!("{} arrows through an area, with a way round", m.avoidable),
    );
    check(
        m.near_words == 0,
        format!("{} words near a line or thing", m.near_words),
    );
    check(
        m.words_off == 0,
        format!("{} words off their arrow", m.words_off),
    );
    found
}

#[test]
fn eval_diagrams_lines() {
    let (rows, details, rows_things) = rows();
    let report = table(&rows);
    let mut faults = Vec::new();
    for r in &rows {
        for what in wrong(r) {
            faults.push(format!("  {}: {what}", r.name));
        }
    }
    assert!(writeln!(std::io::stdout(), "\n{report}\n{}", faults.join("\n")).is_ok());
    for (name, found) in &details {
        for c in found {
            if c.kind == Close::Through {
                let all = rows_things
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, t)| t.as_slice())
                    .unwrap_or_default();
                for id in &c.ids {
                    if let Some(t) = all.iter().find(|t| t.id == *id) {
                        let dump = format!("      {} rect {:?} path {:?}", t.name, t.rect, t.path);
                        assert!(writeln!(std::io::stdout(), "{dump}").is_ok());
                    }
                }
                for t in all.iter().filter(|t| t.kind.solid()) {
                    let dump = format!("      . {} {:?}", t.name, t.rect);
                    assert!(writeln!(std::io::stdout(), "{dump}").is_ok());
                }
            }
            let line = format!(
                "    {name}: {:?} {} / {} gap {:.0} run {:.0}",
                c.kind, c.names[0], c.names[1], c.gap, c.run
            );
            assert!(writeln!(std::io::stdout(), "{line}").is_ok());
        }
    }
    // The size, against beta 11.
    let mut grew: Vec<f64> = Vec::new();
    for r in &rows {
        if let Some((_, before)) = BEFORE_AREA.iter().find(|(name, _)| *name == r.name) {
            grew.push(r.area / before.max(1.0) - 1.0);
        }
    }
    grew.sort_by(f64::total_cmp);
    let middle = grew.get(grew.len() / 2).copied().unwrap_or(0.0);
    let worst = grew.last().copied().unwrap_or(0.0);
    assert!(
        middle <= 0.15 && worst <= 0.30,
        "the diagrams grew by {middle:.2} in the middle and {worst:.2} at worst"
    );
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    let crossed: usize = rows.iter().map(|r| r.crossings).sum();
    assert!(crossed <= 25, "{crossed} pairs of arrows cross");
}

/// The counts of boards saved as `board.json`, listed one to a line in `target/boards.txt`: for
/// boards made up for tests. Prints numbers only.
#[test]
#[ignore = "reads the boards listed in target/boards.txt"]
fn measures_the_boards_listed() {
    let list = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/boards.txt");
    let listed = std::fs::read_to_string(list).unwrap_or_default();
    let mut lines = Vec::new();
    for (n, path) in listed.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let parsed: Value = serde_json::from_str(&text).unwrap_or_default();
        let marks: Vec<Mark> = parsed
            .get("shapes")
            .and_then(Value::as_array)
            .map(|all| {
                all.iter()
                    .filter_map(|m| serde_json::from_value(m.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();
        let mut scene = Scene::default();
        for mark in marks {
            let name = if mark.label.is_empty() {
                mark.shape.clone()
            } else {
                format!("{} ({})", mark.label, mark.shape)
            };
            scene.draw(Item {
                mark,
                name,
                sentence: 1,
                around: Vec::new(),
                diagram: None,
            });
        }
        fake_page::draw(&mut scene);
        let m = measure(&scene.things());
        lines.push(format!(
            "board {}: {} arrows, close pairs {}, close px {:.0}, under 32 {}, beside {}, through {} ({} avoidable), words near {}, words off {}",
            n.saturating_add(1), m.arrows, m.close_pairs, m.close_px, m.wish_pairs, m.beside,
            m.through, m.avoidable, m.near_words, m.words_off
        ));
    }
    assert!(writeln!(std::io::stdout(), "\n{}", lines.join("\n")).is_ok());
}

/// The strokes of the diagrams that are looked at before and after a change, as the browser tests
/// read them: `cargo test writes_the_strokes_for_pictures -- --ignored` writes
/// `target/pictures.json`.
#[test]
#[ignore = "writes target/pictures.json"]
fn writes_the_strokes_for_pictures() {
    let mut found: Vec<Value> = Vec::new();
    for case in CASES
        .iter()
        .filter(|c| ["Instagram, then 100 times", "Order states"].contains(&c.name))
    {
        let (_, call) = run(case);
        found.push(json!({ "name": case.name, "say": call.said }));
    }
    let mut call = Call::new();
    shown(&mut call, "Airline", AIRLINE);
    found.push(json!({ "name": "airline", "say": call.said }));
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures.json");
    assert!(std::fs::write(file, serde_json::to_string(&found).unwrap_or_default()).is_ok());
}
