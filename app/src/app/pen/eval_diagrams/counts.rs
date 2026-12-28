//! Shapes of a plan given a count after they are drawn: the count and the stack it makes must
//! leave every arrow's words, line and head to be seen.

use super::*;
use crate::app::layout::words_at;
use crate::scene::{Point, ThingKind, path_of};

/// The plan of a filmed call.
const FEED: &str = r#"flowchart LR
  phone@{ shape: phone, label: "Phone" }
  gw[Gateway<br/>login, rate limits]
  post[Post service]
  feed[Feed service]
  db[(Database<br/>Postgres)]
  cache{{Feed cache<br/>Redis}}
  phone -->|HTTPS| gw
  gw -->|new post| post
  gw -->|get feed| feed
  post -->|save post| db
  feed -->|read feed| cache
  feed -->|on a miss| db
"#;

/// The least of an arrow that has to show before its words, past any stack, and after them,
/// where its head is.
const SHOWS_LINE: f64 = 14.0;
const SHOWS_HEAD: f64 = 22.0;

/// How much of the way, in pixels, is covered neither by the words nor by anything solid, before
/// the words and after them.
fn seen(way: &[Point], words: Rect, solid: &[Rect]) -> (f64, f64) {
    let (mut before, mut after, mut passed) = (0.0, 0.0, false);
    for pair in way.windows(2) {
        let [a, b] = pair else { continue };
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let steps = (0..1_000_u32).take_while(|&i| f64::from(i) < length);
        for i in steps {
            let at = f64::from(i) / length;
            let point = ((b.0 - a.0).mul_add(at, a.0), (b.1 - a.1).mul_add(at, a.1));
            let here = Rect::new(point.0 - 0.5, point.1 - 0.5, 1.0, 1.0);
            if words.shared(here) > 0.0 {
                passed = true;
            } else if !solid.iter().any(|s| s.shared(here) > 0.0) {
                *(if passed { &mut after } else { &mut before }) += 1.0;
            }
        }
    }
    (before, after)
}

#[test]
fn a_count_given_later_hides_no_arrow_and_no_words() {
    let mut call = Call::new();
    let order = call.plan("d", FEED);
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
    let counted: Vec<Want> = ["Gateway", "Post service", "Feed service"]
        .map(|target| {
            want(Wanted::Count {
                target: target.to_owned(),
                count: "3".to_owned(),
            })
        })
        .into();
    call.say("There are three of each.", &counted);

    let things = call.scene.things();
    // Each stack reaches up and to the right of its place, and its count stands above that.
    let mut solid = Vec::new();
    let mut badges = Vec::new();
    for thing in things
        .iter()
        .filter(|t| !t.kind.joins() && t.kind != ThingKind::Text)
    {
        let r = thing.rect;
        if thing.count.is_some() {
            solid.push(Rect::new(r.x, r.y - 16.0, r.width + 16.0, r.height + 16.0));
            badges.push(Rect::new(r.right() + 5.0, r.y - 41.0, 22.0, 25.0));
        } else {
            solid.push(r);
        }
    }
    assert_eq!(badges.len(), 3);
    let mut faults = Vec::new();
    for arrow in things.iter().filter(|t| t.kind.joins()) {
        let Some(item) = call.scene.item(&arrow.id) else {
            continue;
        };
        let way = path_of(&item.mark);
        let words = words_at(&way, &item.mark.label);
        if badges.iter().any(|b| b.crossed(&way)) {
            faults.push(format!(
                "\"{}\" runs through a count: {way:?}",
                item.mark.label
            ));
        }
        if badges.iter().any(|b| b.shared(words) > 0.0) {
            faults.push(format!("a count on \"{}\": {words:?}", item.mark.label));
        }
        let (before, after) = seen(&way, words, &solid);
        if before < SHOWS_LINE || after < SHOWS_HEAD {
            faults.push(format!(
                "\"{}\" shows {before:.0} before its words and {after:.0} after: {way:?}",
                item.mark.label
            ));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}
