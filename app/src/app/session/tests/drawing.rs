//! What a call does to the board when the person talks over the agent, tried on the whole
//! session: the turn machine, the scene, the pen and the messages to the page.

use std::time::Duration;

use serde_json::json;
use tokio::sync::mpsc;

use super::super::Sayed;
use super::{Handle, Nothing, PageOut, element, run};
use crate::domain::page::{Colour, FromPage, Kind, Stroke, ToPage, Word};
use crate::domain::ports::{SpeechEvent, SpeechSink};
use crate::domain::talk::{Place, Side, Want, Wanted};

fn thing(label: &str, place: Option<(Side, &str)>) -> Want {
    Want {
        they_asked: false,
        on_word: None,
        wanted: Wanted::Thing {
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
    }
}

fn shapes_of(strokes: &[Stroke]) -> Vec<String> {
    strokes
        .iter()
        .map(|stroke| match stroke {
            Stroke::Draw { mark, .. } => mark.shape.clone(),
            Stroke::Move { shape, .. }
            | Stroke::Adjust { shape, .. }
            | Stroke::Erase { shape, .. } => shape.clone(),
        })
        .collect()
}

/// What was sent, in a few words each.
fn tags(seen: &[ToPage]) -> Vec<String> {
    seen.iter()
        .map(|m| match m {
            ToPage::Say {
                sentence,
                text,
                strokes,
                kept,
                ..
            } => {
                format!(
                    "say {sentence} {:?} {} strokes kept={kept}",
                    text.len(),
                    strokes.len()
                )
            }
            ToPage::Stop { sentence, kept } => format!("stop {sentence} kept={kept}"),
            ToPage::SayDone { sentence } => format!("say_done {sentence}"),
            other => format!("{other:?}").chars().take(30).collect(),
        })
        .collect()
}

/// The page: it takes what the session sends, draws silent sentences at once, and says so.
struct Page {
    out: mpsc::Receiver<PageOut>,
    session: Handle,
    seen: Vec<ToPage>,
}

impl Page {
    async fn join() -> Self {
        let (session, _) = run(Nothing);
        session.start().await.await.ok();
        let (page, out) = mpsc::channel(256);
        session.page_connected(1, page).await;
        session.page_message(1, FromPage::Join {}).await;
        Self {
            out,
            session,
            seen: Vec::new(),
        }
    }

    /// Takes what the session sends for `ms`.
    async fn watch(&mut self, ms: u64) {
        let end = tokio::time::Instant::now()
            .checked_add(Duration::from_millis(ms))
            .unwrap_or_else(tokio::time::Instant::now);
        while let Ok(Some(message)) = tokio::time::timeout_at(end, self.out.recv()).await {
            let PageOut::Message(message) = message else {
                continue;
            };
            match &message {
                ToPage::Say {
                    sentence,
                    text,
                    strokes,
                    ..
                } if text.is_empty() => {
                    let finished = shapes_of(strokes);
                    let progress = FromPage::Progress {
                        sentence: *sentence,
                        played_ms: 0,
                        finished,
                    };
                    self.session.page_message(1, progress).await;
                    let played = FromPage::Played {
                        sentence: *sentence,
                    };
                    self.session.page_message(1, played).await;
                }
                ToPage::Stop { sentence, .. } => {
                    let stopped = FromPage::Stopped {
                        sentence: *sentence,
                        played_ms: 0,
                        finished: Vec::new(),
                    };
                    self.session.page_message(1, stopped).await;
                }
                _ => {}
            }
            self.seen.push(message);
        }
    }

    /// The mark of a drawn thing, by its label.
    fn mark(&self, label: &str) -> Option<crate::domain::page::Mark> {
        self.seen.iter().find_map(|message| match message {
            ToPage::Say { strokes, .. } => strokes.iter().find_map(|stroke| match stroke {
                Stroke::Draw { mark, .. } if mark.label == label => Some(mark.clone()),
                _ => None,
            }),
            _ => None,
        })
    }

    async fn sound(&self, event: SpeechEvent) {
        self.session.speech(event).await;
    }

    /// The voice has made this sentence.
    async fn voice(&self, sentence: u64, text: &str) {
        let words = text
            .split_whitespace()
            .zip(0_u64..)
            .map(|(word, i)| Word {
                text: word.to_owned(),
                start_ms: i.saturating_mul(100),
                end_ms: i.saturating_add(1).saturating_mul(100),
            })
            .collect();
        self.sound(SpeechEvent::Voice {
            sentence,
            rate: 24_000,
            words,
            length_ms: 3_000,
        })
        .await;
    }
}

/// A move the person asked for is cut off by their words and thrown away. Going back would put
/// the storage on the server again, so the move goes on to its end, as a stroke of the app's own.
#[tokio::test]
async fn words_that_throw_a_cut_off_move_away_do_not_undo_it() {
    let mut page = Page::join().await;
    let (server, storage) = (
        thing("Server", None),
        thing("Storage", Some((Side::RightOf, "Server"))),
    );
    page.session
        .say(1, String::new(), vec![server], Vec::new())
        .await
        .await
        .ok();
    page.session
        .say(2, String::new(), vec![storage], Vec::new())
        .await
        .await
        .ok();
    page.watch(300).await;
    let (Some(server), Some(storage)) = (page.mark("Server"), page.mark("Storage")) else {
        assert!(
            page.mark("Server").is_some(),
            "not drawn: {:?}",
            tags(&page.seen)
        );
        return;
    };
    // The person drags the storage onto the server.
    let dragged = element(json!({
        "id": storage.shape, "type": "rectangle", "version": 2,
        "x": server.x.saturating_add(10), "y": server.y.saturating_add(10),
        "width": storage.width, "height": storage.height,
    }));
    page.session
        .page_message(
            1,
            FromPage::Shapes {
                changed: dragged.into_iter().collect(),
                removed: Vec::new(),
            },
        )
        .await;
    // They ask for it to be moved, and the agent says so while it moves.
    let text = "Moving the storage out of the way now, so that nothing lies on anything.";
    let moving = Want {
        they_asked: true,
        on_word: None,
        wanted: Wanted::Move {
            target: "Storage".to_owned(),
            place: Some(Place {
                side: Side::RightOf,
                of: "Server".to_owned(),
            }),
            diagram: None,
        },
    };
    let reply = page
        .session
        .say(3, text.to_owned(), vec![moving], Vec::new())
        .await;
    page.watch(100).await;
    assert!(matches!(reply.await, Ok(Sayed::Queued { .. })));
    page.voice(3, text).await;
    page.watch(200).await;
    // Then they talk, with words that object.
    page.sound(SpeechEvent::Talking { at_ms: 0 }).await;
    for settled in [false, true] {
        if settled {
            page.sound(SpeechEvent::Quiet { at_ms: 0 }).await;
        }
        page.sound(SpeechEvent::Heard {
            from_ms: 0,
            until_ms: 0,
            text: "No, wait.".to_owned(),
            sure: true,
            settled,
        })
        .await;
    }
    // The microphone says nothing more, so the remark ends after a second.
    page.watch(1_800).await;
    assert!(
        page.seen
            .iter()
            .any(|m| matches!(m, ToPage::Stop { kept: false, .. })),
        "{:?}",
        tags(&page.seen)
    );
    let stroke_after_the_stop = page.seen.iter().skip_while(|m| !matches!(m, ToPage::Stop { .. })).any(|m| {
        matches!(m, ToPage::Say { text, strokes, kept: false, sentence, .. }
            if text.is_empty() && *sentence > 3 && strokes.iter().any(|s| matches!(s, Stroke::Adjust { .. } | Stroke::Move { .. })))
    });
    assert!(
        stroke_after_the_stop,
        "the move was undone instead of finished: {:?}",
        tags(&page.seen)
    );
}

/// A `say` that the pen refuses only once it is queued ends as a refusal at arrival does.
#[tokio::test]
async fn a_say_refused_when_it_is_queued_is_not_said_and_not_drawn() {
    let mut page = Page::join().await;
    // Words speech is not sure of hold both sentences back, and each is checked on its own.
    page.sound(SpeechEvent::Talking { at_ms: 0 }).await;
    page.sound(SpeechEvent::Heard {
        from_ms: 0,
        until_ms: 0,
        text: "maybe the other one".to_owned(),
        sure: false,
        settled: false,
    })
    .await;
    // A second person is refused, but the board is empty when each is checked.
    let person = |label: &str| {
        let mut want = thing(label, None);
        if let Wanted::Thing { kind, .. } = &mut want.wanted {
            *kind = Kind::Circle;
        }
        want
    };
    let first = page
        .session
        .say(
            1,
            "Here is the user.".to_owned(),
            vec![person("User")],
            Vec::new(),
        )
        .await;
    let second = page
        .session
        .say(
            2,
            "And here is the viewer.".to_owned(),
            vec![person("Viewer")],
            Vec::new(),
        )
        .await;
    // It was nothing: they stop, and the sentences are queued in order.
    page.sound(SpeechEvent::Quiet { at_ms: 0 }).await;
    page.sound(SpeechEvent::Heard {
        from_ms: 0,
        until_ms: 0,
        text: String::new(),
        sure: false,
        settled: true,
    })
    .await;
    page.watch(1_500).await;
    assert!(matches!(first.await, Ok(Sayed::Queued { .. })));
    let answer = second.await;
    assert!(matches!(&answer, Ok(Sayed::Refused(_))), "{answer:?}");
    page.voice(1, "Here is the user.").await;
    page.voice(2, "And here is the viewer.").await;
    page.watch(500).await;
    let said: Vec<u64> = page
        .seen
        .iter()
        .filter_map(|m| match m {
            ToPage::Say { sentence, .. } => Some(*sentence),
            _ => None,
        })
        .collect();
    assert_eq!(said, [1], "the refused sentence is not said or drawn");
    // The turn machine is not left waiting for it: the next sentence is queued as usual.
    let third = page
        .session
        .say(3, "Next.".to_owned(), Vec::new(), Vec::new())
        .await;
    page.watch(300).await;
    assert!(matches!(third.await, Ok(Sayed::Queued { .. })));
}
