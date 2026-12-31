//! How large flowcharts with areas look, in numbers: crossings, the longest slanting line, how
//! much of the board is empty, and how much longer the arrows are than they need be.

use super::*;
use crate::app::layout::words_at;
use crate::scene::path_of;
use crate::scene::{ThingKind, crossings, length};

/// The system of a real call, as it was first asked for.
const PHOTOS: &str = r#"flowchart LR
  title Instagram
  subgraph client [Client]
    app@{ shape: phone, label: "Phone app" }
  end
  subgraph edge [Edge]
    cdn@{ shape: cloud, label: "CDN<br/>photos near users" }
    gw[API gateway<br/>login, rate limit]
  end
  subgraph posting [Posting]
    post[Post service<br/>upload links]
    db[(Posts DB<br/>sharded by user)]
    q[[New post queue<br/>Kafka]]
    media[Media workers<br/>resize photos]
    s3[/Photo storage<br/>S3/]
  end
  app -->|API calls| gw
  app -->|gets photos| cdn
  app -->|uploads photo| s3
  cdn -->|on a miss| s3
  gw -->|new post| post
  post -->|saves post| db
  post -->|post event| q
  media -->|takes jobs| q
  media -->|writes sizes| s3
"#;

/// The same after "now a hundred times more people".
const PHOTOS_SCALED: &str = r#"flowchart LR
  title Instagram
  subgraph client [Client]
    app@{ shape: phone, label: "Phone app" }
  end
  subgraph edge [Edge]
    cdn@{ shape: cloud, label: "CDN<br/>photos near users" }
    gw@{ shape: procs, label: "API gateway<br/>login, rate limit" }
  end
  subgraph posting [Posting]
    post@{ shape: procs, label: "Post service<br/>upload links" }
    db@{ shape: database, label: "Posts DB<br/>sharded by user", count: 200 }
    q[[New post queue<br/>Kafka, 1000 partitions]]
    media@{ shape: service, label: "Media workers<br/>resize photos", count: 4000 }
    s3[/Photo storage<br/>S3, old ones cold/]
  end
  subgraph feed [Home feed]
    fan[Fan-out workers<br/>skip huge accounts]
    graphdb[(Follow graph<br/>who follows whom)]
    reader[Feed service<br/>builds the page]
    cache{{Feed cache<br/>Redis, post ids}}
  end
  app -->|API calls| gw
  app -->|gets photos| cdn
  app -->|uploads photo| s3
  cdn -->|on a miss| s3
  gw -->|new post| post
  gw -->|open feed| reader
  post -->|saves post| db
  post -->|post event| q
  media -->|takes jobs| q
  media -->|writes sizes| s3
  fan -->|takes posts| q
  fan -->|asks followers| graphdb
  fan -->|adds post id| cache
  reader -->|reads ids| cache
  reader -->|loads posts| db
"#;

const VIDEOS: &str = r#"flowchart LR
  title TikTok
  app@{ shape: phone, label: "Phone app" }
  subgraph upload [Upload]
    api[Upload service]
    raw[/Raw videos/]
    q[[Video queue]]
    enc@{ shape: procs, label: "Transcoders" }
    out[/Encoded videos/]
  end
  subgraph feed [For You]
    events[[Watch events]]
    feats[(Features)]
    rank[Ranking model]
    fy[Feed service]
  end
  meta[(Video metadata)]
  cdn@{ shape: cloud, label: "CDN" }
  app -->|video chunks| api
  api -->|raw file| raw
  api -->|new video job| q
  q -->|jobs| enc
  enc -->|reads raw| raw
  enc -->|writes segments| out
  enc -->|marks ready| meta
  cdn -->|cache miss| out
  app -->|plays segments| cdn
  app -->|watch time| events
  events -->|signals| feats
  feats -->|scores| rank
  app -->|opens feed| fy
  fy -->|asks| rank
  fy -->|reads| meta
"#;

const PAYMENTS: &str = r#"flowchart LR
  title Payments
  shopper@{ shape: person, label: "Shopper" }
  subgraph shop [Shop]
    web@{ shape: browser, label: "Checkout page" }
    orders[Order service]
    orderdb[(Orders)]
  end
  subgraph pay [Payments]
    api[Payment API]
    risk[Fraud check]
    ledger[(Ledger)]
    hooks[[Webhook queue]]
    worker[Webhook worker]
  end
  subgraph banks [Outside]
    acquirer@{ shape: cloud, label: "Card network" }
    bank[Bank]
  end
  mail[Receipt mailer]
  shopper -->|pays| web
  web -->|places| orders
  orders -->|saves| orderdb
  web -->|card token| api
  api -->|scores| risk
  api -->|records| ledger
  api -->|authorises| acquirer
  acquirer -->|settles| bank
  acquirer -->|webhook| hooks
  hooks -->|events| worker
  worker -->|updates| ledger
  worker -->|tells| orders
  worker -->|asks to send| mail
"#;

/// Each case is one plan, or a plan and what it is changed to.
pub(super) const LARGE: [(&str, &[&str]); 4] = [
    ("photos", &[PHOTOS]),
    ("photos, scaled up", &[PHOTOS, PHOTOS_SCALED]),
    ("videos", &[VIDEOS]),
    ("payments", &[PAYMENTS]),
];

struct Looks {
    crossings: usize,
    /// The longest straight part that is neither level nor upright, in pixels.
    slant: f64,
    /// The share of the diagram's room that no part is in.
    empty: f64,
    /// The arrows' length over the least they could have.
    detour: f64,
    /// Everything wrong with it, by the board's own checks.
    faults: usize,
    /// How large it is shown when all of it has to fit a screen of 1440 by 900.
    zoom: f64,
    /// Words of arrows that another arrow runs through.
    struck: usize,
    /// Words of arrows over an area's edge or name.
    clashes: usize,
}

fn looks(scene: &Scene) -> Looks {
    let things = scene.things();
    let parts: Vec<Rect> = things
        .iter()
        .filter(|t| t.kind.solid() && !t.titled && t.kind != ThingKind::Text)
        .map(|t| t.rect)
        .collect();
    let all = things
        .iter()
        .map(|t| t.rect)
        .reduce(Rect::union)
        .unwrap_or_default();
    let filled: f64 = parts.iter().map(|r| r.width * r.height).sum();
    let mut slant = 0.0_f64;
    let (mut drawn, mut least) = (0.0, 0.0);
    for arrow in things.iter().filter(|t| t.kind.joins()) {
        for pair in arrow.path.windows(2) {
            if let [a, b] = pair
                && (a.0 - b.0).abs() > 4.0
                && (a.1 - b.1).abs() > 4.0
            {
                slant = slant.max(length(&[*a, *b]));
            }
        }
        let ends: Vec<Rect> = arrow
            .ends
            .iter()
            .flatten()
            .filter_map(|id| things.iter().find(|t| t.id == *id).map(|t| t.rect))
            .collect();
        if let [a, b] = ends.as_slice() {
            let across = (b.x - a.right()).max(a.x - b.right()).max(0.0);
            let down = (b.y - a.bottom()).max(a.y - b.bottom()).max(0.0);
            drawn += length(&arrow.path);
            least += across.hypot(down).max(20.0);
        }
    }
    // Where the page writes each arrow's words: in the middle of the points of its way.
    let struck = things
        .iter()
        .filter(|t| t.kind.joins())
        .filter_map(|t| {
            let mark = &scene.item(&t.id)?.mark;
            (!mark.label.is_empty()).then(|| (&t.id, words_at(&path_of(mark), &mark.label)))
        })
        .filter(|(id, words)| {
            things
                .iter()
                .any(|o| o.kind.joins() && o.id != **id && words.crossed(&o.path))
        })
        .count();
    // Words over an area's edge or name.
    let edges: Vec<Rect> = things
        .iter()
        .filter(|t| t.titled && t.kind == ThingKind::Box)
        .flat_map(|t| {
            let r = t.rect;
            let letters = t.text.as_ref().map_or(0, |w| w.chars().count());
            let title = f64::from(u32::try_from(letters).unwrap_or(0)) * 11.0;
            [
                Rect::new(r.x, r.y - 3.0, r.width, 6.0),
                Rect::new(r.x, r.bottom() - 3.0, r.width, 6.0),
                Rect::new(r.x - 3.0, r.y, 6.0, r.height),
                Rect::new(r.right() - 3.0, r.y, 6.0, r.height),
                Rect::new(r.x + (r.width - title) / 2.0, r.y, title, 40.0),
            ]
        })
        .collect();
    let clashes = things
        .iter()
        .filter(|t| t.kind.joins())
        .filter_map(|t| {
            let mark = &scene.item(&t.id)?.mark;
            (!mark.label.is_empty()).then(|| words_at(&path_of(mark), &mark.label))
        })
        .filter(|words| edges.iter().any(|edge| edge.shared(*words) > 0.0))
        .count();
    Looks {
        zoom: (1440.0 / all.width.max(1.0))
            .min(900.0 / all.height.max(1.0))
            .min(1.0),
        struck,
        clashes,
        crossings: crossings(&things, &[]).len(),
        slant,
        empty: 1.0 - filled / (all.width * all.height).max(1.0),
        detour: drawn / least.max(1.0),
        faults: scene.problems().len(),
    }
}

fn run(steps: &[&str]) -> Looks {
    let mut call = Call::new();
    for plan in steps {
        let order = call.plan("d", plan);
        for pair in order.chunks(2) {
            let wants: Vec<Want> = pair
                .iter()
                .map(|target| {
                    want(Wanted::Show {
                        target: target.clone(),
                        diagram: None,
                    })
                })
                .collect();
            call.say("Here they are.", &wants);
        }
    }
    looks(&call.scene)
}

#[test]
fn eval_diagrams_large() {
    let mut lines =
        vec!["large flowchart       crossings  slant_px  empty  length/least  faults  zoom  words_struck  on_edges".to_owned()];
    for (name, steps) in LARGE {
        let found = run(steps);
        assert!(
            found.slant <= 0.0,
            "{name}: a slanting line of {}",
            found.slant
        );
        assert_eq!(found.faults, 0, "{name}");
        assert!(
            found.crossings <= 6,
            "{name}: {} crossings",
            found.crossings
        );
        assert!(
            found.detour <= 1.5,
            "{name}: arrows {} of the least",
            found.detour
        );
        assert!(
            // Lines 14 from shapes and shapes 40 apart take a point or two of the zoom.
            found.zoom >= 0.58,
            "{name}: fits a screen only at {}",
            found.zoom
        );
        assert!(found.struck == 0, "{name}: {} words struck", found.struck);
        assert_eq!(
            found.clashes, 0,
            "{name}: words over an area's edge or name"
        );
        lines.push(format!(
            "large {name:<22} {:>8}  {:>8.0}  {:>4.0}%  {:>12.2}  {:>6}  {:>3.0}%  {:>12}  {:>8}",
            found.crossings,
            found.slant,
            found.empty * 100.0,
            found.detour,
            found.faults,
            found.zoom * 100.0,
            found.struck,
            found.clashes
        ));
    }
    let mut out = std::io::stdout();
    assert!(writeln!(out, "\n{}", lines.join("\n")).is_ok());
}

#[test]
fn an_area_is_as_large_as_what_is_shown_in_it() {
    let mut call = Call::new();
    call.plan("d", PHOTOS);
    let show = |call: &mut Call, target: &str| {
        call.say(
            "Here it is.",
            &[want(Wanted::Show {
                target: target.to_owned(),
                diagram: None,
            })],
        );
        let things = call.scene.things();
        let of = |name: &str| things.iter().find(|t| t.name == name).map(|t| t.rect);
        (of("Posting"), of("Post service"), of("Posts DB"))
    };
    let (area, ..) = show(&mut call, "Posting");
    assert_eq!(area, None, "nothing to draw it round yet");
    let (area, first, _) = show(&mut call, "Post service");
    assert!(area.is_some(), "the area comes with its first part");
    let (area, first) = (area.unwrap_or_default(), first.unwrap_or_default());
    assert!(area.contains(first));
    assert!(area.width < first.width + 90.0, "{area:?} round {first:?}");
    assert!(
        area.height < first.height + 110.0,
        "{area:?} round {first:?}"
    );
    let (grown, _, second) = show(&mut call, "Posts DB");
    let (grown, second) = (grown.unwrap_or_default(), second.unwrap_or_default());
    assert!(grown.contains(first) && grown.contains(second), "{grown:?}");
    assert!(grown.width > area.width, "{grown:?}");
}
