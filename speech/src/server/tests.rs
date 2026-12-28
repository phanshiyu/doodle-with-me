//! The server over a real socket with the fake models.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use doodle_speech_protocol::{Frame, ToApp, ToSpeech, read_frame};

use super::{Engines, ServerError, serve};
use crate::ears::fake::FakeEar;
use crate::voice::fake::{FakeSpeaker, RATE};
use crate::words::fake::FakeRecogniser;

fn engines(per_word: Duration) -> Engines {
    Engines {
        ear: Box::new(FakeEar::new()),
        recogniser: Box::new(FakeRecogniser),
        backup: None,
        speaker: Box::new(FakeSpeaker { per_word }),
        ears_name: "e".to_owned(),
        words_name: "w".to_owned(),
        voice_name: "v".to_owned(),
    }
}

/// The app's end of a connection to a server with fake models.
struct App(UnixStream);

impl App {
    fn start(per_word: Duration) -> Option<Self> {
        let (ours, theirs) = UnixStream::pair().ok()?;
        ours.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        ours.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
        let engines = engines(per_word);
        std::thread::spawn(move || serve(theirs, engines));
        Some(Self(ours))
    }

    fn ask(&mut self, message: &ToSpeech) {
        let written = message.frame().map(|frame| frame.write(&mut self.0));
        assert!(matches!(written, Ok(Ok(()))));
    }

    fn microphone(&mut self, level: i16, ms: usize) {
        let frame = Frame::Microphone(vec![level; ms.saturating_mul(16)]);
        assert!(frame.write(&mut self.0).is_ok());
    }

    /// The next message, or the sound frame's sentence and length.
    fn next(&mut self) -> Option<Result<ToApp, (u64, usize)>> {
        match read_frame(&mut self.0).ok()?? {
            Frame::Message(json) => ToApp::parse(&json).ok().map(Ok),
            Frame::Voice { sentence, samples } => Some(Err((sentence, samples.len()))),
            Frame::Microphone(_) => None,
        }
    }

    fn message(&mut self) -> Option<ToApp> {
        self.next()?.ok()
    }
}

fn speak(sentence: u64, text: &str) -> ToSpeech {
    ToSpeech::Speak {
        sentence,
        text: text.to_owned(),
    }
}

#[test]
fn ready_names_the_models_and_a_sentence_is_spoken_in_order() {
    let Some(mut app) = App::start(Duration::ZERO) else {
        return;
    };
    assert!(matches!(
        app.message(),
        Some(ToApp::Ready { ears, words, voice }) if (ears.as_str(), words.as_str(), voice.as_str()) == ("e", "w", "v")
    ));
    app.ask(&speak(1, "one two"));
    assert!(matches!(
        app.message(),
        Some(ToApp::Voice {
            sentence: 1,
            rate: RATE,
            length_ms: 200,
            ..
        })
    ));
    assert!(matches!(app.next(), Some(Err((1, 800)))));
    assert!(matches!(app.next(), Some(Err((1, 800)))));
    assert_eq!(app.message(), Some(ToApp::VoiceDone { sentence: 1 }));
}

#[test]
fn talking_quiet_and_the_words_arrive() {
    let Some(mut app) = App::start(Duration::ZERO) else {
        return;
    };
    assert!(app.message().is_some());
    app.microphone(0, 500);
    app.microphone(5_000, 100);
    assert_eq!(app.message(), Some(ToApp::Talking { at_ms: 500 }));
    app.microphone(0, 300);
    assert_eq!(app.message(), Some(ToApp::Quiet { at_ms: 600 }));
    assert_eq!(
        app.message(),
        Some(ToApp::Heard {
            from_ms: 500,
            until_ms: 600,
            text: "box".to_owned(),
            sure: true,
            settled: true,
        })
    );
}

#[test]
fn a_cancel_stops_the_work_and_nothing_of_it_follows() {
    // Long enough that the cancel arrives while the first sentence is being made.
    let Some(mut app) = App::start(Duration::from_secs(2)) else {
        return;
    };
    assert!(app.message().is_some());
    app.ask(&speak(1, "one two three"));
    app.ask(&speak(2, "four"));
    app.ask(&ToSpeech::Cancel { sentence: 2 });
    assert_eq!(app.message(), Some(ToApp::Cancelled { sentence: 2 }));
    app.ask(&speak(3, ""));
    // The next thing is about sentence 3, at once: 1 and 2 are gone.
    assert!(matches!(
        app.message(),
        Some(ToApp::Voice { sentence: 3, .. })
    ));
}

#[test]
fn a_bad_message_is_reported_and_the_connection_goes_on() {
    let Some(mut app) = App::start(Duration::ZERO) else {
        return;
    };
    assert!(app.message().is_some());
    let bad = Frame::Message(b"{\"type\":\"sing\"}".to_vec());
    assert!(bad.write(&mut app.0).is_ok());
    assert!(app.0.flush().is_ok());
    assert!(matches!(
        app.message(),
        Some(ToApp::Failed { what, sentence: None }) if what == "bad_message"
    ));
    app.ask(&speak(1, "one"));
    assert!(matches!(app.message(), Some(ToApp::Voice { .. })));
}

#[test]
fn the_server_ends_when_the_app_stops_reading() {
    let pair = UnixStream::pair();
    assert!(pair.is_ok());
    let Ok((mut app, theirs)) = pair else { return };
    let (done, ended) = std::sync::mpsc::channel();
    let engines = engines(Duration::ZERO);
    std::thread::spawn(move || done.send(serve(theirs, engines)));
    // Far more sound than the socket holds, none of which is read.
    let long = speak(1, &"word ".repeat(300));
    let written = long.frame().map(|frame| frame.write(&mut app));
    assert!(matches!(written, Ok(Ok(()))));
    let result = ended.recv_timeout(Duration::from_secs(10));
    assert!(matches!(result, Ok(Err(ServerError::Lost))), "{result:?}");
    drop(app);
}
