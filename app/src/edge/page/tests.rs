use serde::Deserialize;
use serde_json::Value;

use super::socket::{message_from, sound_from};
use crate::domain::page::{FromPage, Shape, ToPage};

/// The file the page's own tests read.
const EXAMPLES: &str = include_str!("../../../../board/src/protocol/examples.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Examples {
    to_page: Vec<Value>,
    to_app: Vec<Value>,
}

fn examples() -> Examples {
    let parsed = serde_json::from_str(EXAMPLES);
    assert!(parsed.is_ok(), "{:?}", parsed.err());
    parsed.unwrap_or_else(|_: serde_json::Error| Examples {
        to_page: Vec::new(),
        to_app: Vec::new(),
    })
}

fn round_trips<T: serde::Serialize + for<'a> Deserialize<'a>>(examples: &[Value]) {
    for example in examples {
        let parsed = serde_json::from_value::<T>(example.clone());
        assert!(parsed.is_ok(), "{example}: {:?}", parsed.err());
        let written = parsed
            .ok()
            .and_then(|message| serde_json::to_value(message).ok());
        assert_eq!(written.as_ref(), Some(example));
    }
}

#[test]
fn every_example_message_is_read_and_written_as_it_stands() {
    let examples = examples();
    assert_eq!(examples.to_page.len(), 10);
    assert_eq!(examples.to_app.len(), 11);
    round_trips::<ToPage>(&examples.to_page);
    round_trips::<FromPage>(&examples.to_app);
}

#[test]
fn a_mark_and_an_element_are_told_apart() {
    let board = examples()
        .to_page
        .into_iter()
        .find(|message| message.get("type") == Some(&Value::String("board".to_owned())));
    let Some(Ok(ToPage::Board { shapes })) = board.map(serde_json::from_value::<ToPage>) else {
        assert!(EXAMPLES.is_empty(), "the board example is gone");
        return;
    };
    assert!(matches!(
        shapes.as_slice(),
        [.., Shape::Mark(_), Shape::Element(_)]
    ));
}

#[test]
fn what_is_not_a_message_is_refused() {
    let many = format!(
        r#"{{"type":"progress","sentence":1,"played_ms":0,"finished":[{}]}}"#,
        ["\"s\""; 257].join(",")
    );
    let long = format!(
        r#"{{"type":"shapes","changed":[],"removed":["{}"]}}"#,
        "x".repeat(129)
    );
    for json in [
        "",
        "[]",
        r#"{"type":"shout"}"#,
        r#"{"type":"join","more":1}"#,
        r#"{"type":"mute"}"#,
        r#"{"type":"mute","on":"yes"}"#,
        r#"{"type":"played","sentence":-1}"#,
        r#"{"type":"played","sentence":1.5}"#,
        r#"{"type":"shapes","changed":[{"id":"a"}],"removed":[]}"#,
        r#"{"type":"shapes","changed":[{"id":"","type":"x","version":1}],"removed":[]}"#,
        &many,
        &long,
    ] {
        assert_eq!(message_from(json), None, "{json}");
    }
    assert_eq!(message_from(r#"{"type":"join"}"#), Some(FromPage::Join {}));
}

#[test]
fn only_whole_microphone_frames_are_sound() {
    assert_eq!(sound_from(&[1, 1, 0, 0, 128]), Some(vec![1, i16::MIN]));
    assert_eq!(sound_from(&[1]), Some(Vec::new()));
    assert_eq!(sound_from(&[]), None);
    assert_eq!(sound_from(&[2, 1, 0]), None);
    assert_eq!(sound_from(&[1, 1]), None);
    assert_eq!(sound_from(&vec![1; 64_003]), None);
}
