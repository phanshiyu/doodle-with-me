use std::time::Duration;

use super::{ELK, Elk};
use crate::domain::arrange::{Area, Arranger as _, Link, Part, Question};

fn question() -> Question {
    let part = |area| Part {
        width: 180.0,
        height: 80.0,
        area,
        still: false,
    };
    let link = |from: &str, to: &str, words| Link {
        from: from.to_owned(),
        to: to.to_owned(),
        words,
    };
    Question {
        across: true,
        backwards: false,
        heading: 52.0,
        padding: 28.0,
        clear: 32.0,
        parts: vec![part(Some(0)), part(None), part(None)],
        areas: vec![Area {
            parent: None,
            title: 60.0,
            across: None,
        }],
        links: vec![
            link("p0", "p1", (70.0, 30.0)),
            link("p1", "p2", (0.0, 0.0)),
            link("a0", "p2", (0.0, 0.0)),
            link("p1", "p1", (0.0, 0.0)),
        ],
    }
}

#[tokio::test]
async fn sets_out_every_part_area_and_arrow() {
    let answer = Elk::default().arrange(question()).await;
    let answer = answer.unwrap_or_else(|| crate::domain::arrange::Answer {
        parts: Vec::new(),
        areas: Vec::new(),
        ways: Vec::new(),
        words: Vec::new(),
    });
    assert_eq!((answer.parts.len(), answer.areas.len()), (3, 1));
    let bends: Vec<bool> = answer.ways.iter().map(|way| way.len() >= 2).collect();
    assert_eq!(bends, [true, true, true, false]);
    assert!(answer.words.first().is_some_and(Option::is_some));
    // The first part is in the area, and the second is right of both.
    let [part, next, _] = answer.parts.as_slice() else {
        return assert_eq!(answer.parts.len(), 3);
    };
    let area = answer.areas.first().copied().unwrap_or_default();
    let [area_end, part_end] = [area, *part].map(|r| r[0] + r[2]);
    assert!(area[0] < part[0] && part_end < area_end && area_end < next[0]);
}

#[tokio::test]
async fn the_same_question_gets_the_same_answer() {
    let elk = Elk::default();
    let first = elk.arrange(question()).await;
    assert!(first.is_some());
    assert_eq!(first, elk.arrange(question()).await);
}

#[tokio::test]
async fn no_runner_a_failing_one_and_a_slow_one_give_no_answer() {
    for (runner, most) in [
        ("/nowhere/jsc", 2_000),
        ("/usr/bin/false", 2_000),
        ("/usr/bin/true", 2_000),
        (super::RUNNER, 1),
    ] {
        let elk = Elk {
            runner: runner.into(),
            most: Duration::from_millis(most),
        };
        assert_eq!(elk.arrange(question()).await, None, "{runner}");
    }
}

/// The file is the one from npm: `elkjs@0.12.2`, `lib/elk-worker.min.js`.
#[test]
fn elk_is_unchanged() {
    // FNV-1a, enough to notice an edit; the SHA-256 is in the folder's README.
    let sum = ELK.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    assert_eq!((ELK.len(), sum), (1_634_903, 0xe629_6dd4_185e_fcf1));
}
