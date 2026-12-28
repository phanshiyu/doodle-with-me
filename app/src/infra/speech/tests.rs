use std::ffi::OsString;
use std::sync::Mutex;

use super::*;
use crate::domain::ports::{SpeechEvent, SpeechLost};

#[derive(Default)]
struct Heard(Mutex<Vec<SpeechEvent>>);

impl SpeechSink for Heard {
    fn speech(&self, event: SpeechEvent) -> Later<'_> {
        if let Ok(mut heard) = self.0.lock() {
            heard.push(event);
        }
        Box::pin(std::future::ready(()))
    }
}

fn run(program: &str) -> (Vec<SpeechEvent>, PathBuf, bool) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let Ok(runtime) = runtime else {
        return (Vec::new(), PathBuf::new(), false);
    };
    runtime.block_on(async {
        let sink = Arc::new(Heard::default());
        let config = Config {
            program: program.into(),
            models: "models".into(),
            picks: Vec::new(),
        };
        let started = start(config, Arc::clone(&sink) as Arc<dyn SpeechSink>);
        let Ok((speech, folder)) = started else {
            return (Vec::new(), PathBuf::new(), false);
        };
        let there = folder.exists();
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        speech.close().await;
        let heard = sink.0.lock().map(|h| h.clone()).unwrap_or_default();
        (heard, folder, there)
    })
}

#[test]
fn three_deaths_and_it_is_given_up_on_leaving_nothing() {
    let (heard, folder, there) = run("/usr/bin/false");
    assert!(there);
    assert_eq!(
        heard,
        [
            SpeechEvent::Restarted,
            SpeechEvent::Restarted,
            SpeechEvent::Lost(SpeechLost::Crashes)
        ]
    );
    assert!(!folder.exists());
}

#[test]
fn a_program_that_is_not_there_is_said_at_once() {
    let (heard, folder, _) = run("/nowhere/doodle-speech");
    assert_eq!(heard, [SpeechEvent::Lost(SpeechLost::Start)]);
    assert!(!folder.exists());
}

#[test]
fn a_call_keeps_its_voice_when_speech_starts_again() {
    let line = Line::default();
    assert_eq!(socket::kept_voice(&[], &line), Vec::<OsString>::new());
    if let Ok(mut voice) = line.voice.lock() {
        *voice = Some("chatterbox".to_owned());
    }
    assert_eq!(socket::kept_voice(&[], &line), ["--voice", "chatterbox"]);
    let picked: Vec<OsString> = vec!["--voice".into(), "kokoro-heart".into()];
    assert_eq!(socket::kept_voice(&picked, &line), Vec::<OsString>::new());
}
