//! `doodle-speech <socket path> --models <dir>... [--ears NAME] [--words NAME] [--voice NAME]`: holds the speech models and talks to the app
//! over its socket. It ends when the app closes the connection.

mod ears;
#[cfg(test)]
mod eval;
mod models;
mod server;
mod sound;
mod voice;
mod words;

use std::ffi::OsString;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use models::Picks;

#[derive(Debug, thiserror::Error)]
#[error(
    "usage: doodle-speech <socket path> --models <dir>... [--ears NAME] [--words NAME] [--voice NAME]"
)]
struct Usage;

#[derive(Debug, PartialEq, Eq)]
struct Arguments {
    socket: PathBuf,
    /// Searched in order for each model file.
    models: Vec<PathBuf>,
    picks: Picks,
}

fn arguments(mut given: impl Iterator<Item = OsString>) -> Option<Arguments> {
    let (mut socket, mut models) = (None, Vec::new());
    let mut picks = Picks::default();
    while let Some(argument) = given.next() {
        let name = |given: &mut dyn Iterator<Item = OsString>| given.next()?.into_string().ok();
        if argument == "--models" {
            models.push(PathBuf::from(given.next()?));
        } else if argument == "--ears" {
            picks.ears = Some(name(&mut given)?);
        } else if argument == "--words" {
            picks.words = Some(name(&mut given)?);
        } else if argument == "--voice" {
            picks.voice = Some(name(&mut given)?);
        } else if socket.is_none() {
            socket = Some(PathBuf::from(argument));
        } else {
            return None;
        }
    }
    Some(Arguments {
        socket: socket?,
        models: (!models.is_empty()).then_some(models)?,
        picks,
    })
}

/// The chosen models, loaded. The error is a code for the app and a line for the log, which
/// names the model.
fn load(
    runtime: &words::Runtime,
    dirs: &[PathBuf],
    picks: &Picks,
) -> Result<server::Engines, (&'static str, String)> {
    let chosen = models::choose(dirs, picks).map_err(|error| ("models", error.to_string()))?;
    let of = |model: &str, error: &dyn std::fmt::Display| format!("model {model}: {error}");
    let ear = ears::load(&chosen.ears.adapter)
        .map_err(|error| ("models", of(&chosen.ears.name, &error)))?;
    let recogniser = words::load(runtime, &chosen.words.adapter, &chosen.words.files)
        .map_err(|error| ("recognition", of(&chosen.words.name, &error)))?;
    let speaker = voice::load(
        runtime,
        &chosen.voice.adapter,
        &chosen.voice.files,
        &chosen.voice.settings,
    )
    .map_err(|error| ("synthesis", of(&chosen.voice.name, &error)))?;
    Ok(server::Engines {
        ear,
        recogniser,
        speaker,
        ears_name: chosen.ears.name,
        words_name: chosen.words.name,
        voice_name: chosen.voice.name,
    })
}

/// Loads the models and serves until the app goes away.
fn run(arguments: &Arguments) -> Result<(), String> {
    let socket = UnixStream::connect(&arguments.socket)
        .map_err(|error| format!("cannot connect to the app: {error}"))?;
    let report = socket
        .try_clone()
        .map_err(|error| format!("cannot use the socket: {error}"))?;
    let started = Instant::now();
    // Kept until the end: every model session runs in it.
    let runtime = words::runtime().map_err(|error| ("recognition", error.to_string()));
    let loaded = runtime.and_then(|runtime| {
        load(&runtime, &arguments.models, &arguments.picks).map(|engines| (runtime, engines))
    });
    let (_runtime, engines) = loaded.map_err(|(what, line)| {
        server::report_failure(report, what);
        line
    })?;
    tracing::info!(ms = started.elapsed().as_millis(), "models loaded");
    server::serve(socket, engines).map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    // Stderr only, and nothing anyone said: sizes and times.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .init();
    let result = arguments(std::env::args_os().skip(1))
        .ok_or_else(|| Usage.to_string())
        .and_then(|arguments| run(&arguments));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "stopping");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(given: &[&str]) -> Option<Arguments> {
        arguments(given.iter().map(OsString::from))
    }

    #[test]
    fn the_socket_and_the_models_folder_are_both_needed() {
        let both = Some(Arguments {
            socket: "s".into(),
            models: vec!["m".into()],
            picks: Picks::default(),
        });
        assert_eq!(parse(&["s", "--models", "m"]), both);
        assert_eq!(parse(&["--models", "m", "s"]), both);
        let two = parse(&["s", "--models", "m", "--models", "n"]);
        assert_eq!(two.map(|a| a.models), Some(vec!["m".into(), "n".into()]));
        for bad in [
            &["s"][..],
            &["--models", "m"],
            &["s", "--models"],
            &["s", "t"],
            &["s", "--models", "m", "--voice"],
        ] {
            assert_eq!(parse(bad), None);
        }
    }

    #[test]
    fn each_slot_can_be_picked_by_name() {
        let picked = parse(&[
            "s", "--models", "m", "--ears", "a", "--words", "b", "--voice", "c",
        ]);
        assert_eq!(
            picked.map(|a| a.picks),
            Some(Picks {
                ears: Some("a".to_owned()),
                words: Some("b".to_owned()),
                voice: Some("c".to_owned()),
            })
        );
    }

    /// Every model in the list goes through the tests of its slot, with speech made by the
    /// default voice. Run with `DOODLE_MODELS=<dir>[:<dir>] cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the model files, which are not in the repository"]
    fn the_listed_models_pass_the_tests_of_their_slot() {
        let Some(given) = option_env!("DOODLE_MODELS") else {
            return;
        };
        let dirs: Vec<PathBuf> = given.split(':').map(PathBuf::from).collect();
        let runtime = words::runtime();
        assert!(runtime.is_ok());
        let Ok(runtime) = runtime else { return };
        let voices = models::voices();
        assert!(voices.len() > 1);
        let mut speech = Vec::new();
        for voice in voices {
            let picks = Picks {
                voice: Some(voice),
                ..Picks::default()
            };
            let loaded = load(&runtime, &dirs, &picks);
            assert!(loaded.is_ok(), "{:?}", loaded.err());
            let Ok(mut engines) = loaded else { return };
            voice::suite::check(engines.speaker.as_mut());
            speech = spoken(engines.speaker.as_mut(), "Please draw a box.");
            ears::suite::check(
                &|| ears::load("silero").unwrap_or_else(|_| Box::new(ears::fake::FakeEar::new())),
                &speech,
            );
        }
        for words in models::recognisers() {
            let picks = Picks {
                words: Some(words.clone()),
                ..Picks::default()
            };
            let loaded = load(&runtime, &dirs, &picks);
            assert!(loaded.is_ok(), "{words}: {:?}", loaded.err());
            let Ok(mut engines) = loaded else { return };
            words::suite::check(engines.recogniser.as_mut(), &speech, "box");
        }
    }

    /// The sentence as microphone sound: 16 kHz, without the silence around it.
    fn spoken(speaker: &mut dyn voice::Speaker, text: &str) -> Vec<i16> {
        let mut samples = Vec::new();
        let made = speaker.say(100, text, &voice::Cancel::default(), &mut |part| {
            if let voice::Speech::Sound(sound) = part {
                samples.extend(sound);
            }
        });
        assert!(made.is_ok());
        let loud = |sample: &i16| sample.unsigned_abs() > 330;
        let from = samples.iter().position(loud).unwrap_or(0);
        let to = samples.iter().rposition(loud).unwrap_or(0);
        let rate = u64::from(speaker.rate());
        let inside = samples.get(from..to).unwrap_or_default();
        let length = u64::try_from(inside.len())
            .unwrap_or(0)
            .saturating_mul(16_000)
            .checked_div(rate)
            .unwrap_or(0);
        (0..length)
            .filter_map(|at| usize::try_from(at.saturating_mul(rate) / 16_000).ok())
            .filter_map(|at| inside.get(at).copied())
            .collect()
    }
}
