//! `doodle-speech <socket path> --models <dir>... [--ears NAME] [--words NAME] [--voice NAME]`: holds the speech models and talks to the app
//! over its socket. It ends when the app closes the connection.
//!
//! With `--list`, `--fetch`, `--check` or `--remove` in place of the socket it looks after the
//! model files instead, for `doodle-with-me setup`, `check` and `remove`.

mod ears;
#[cfg(test)]
mod eval;
mod models;
mod server;
mod sound;
mod voice;
mod words;

use std::ffi::OsString;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use models::Picks;

#[derive(Debug, thiserror::Error)]
#[error(
    "usage: doodle-speech <socket path> | --list | --fetch | --check [--say FILE] | --remove, then \
     --models <dir>... [--ears NAME] [--words NAME] [--voice NAME]"
)]
struct Usage;

#[derive(Debug, PartialEq, Eq)]
enum Job {
    /// Serve the app behind this socket.
    Serve(PathBuf),
    List,
    Fetch,
    /// Load the models, and say a sentence into a file if one is named.
    Check {
        say: Option<PathBuf>,
    },
    Remove,
}

#[derive(Debug, PartialEq, Eq)]
struct Arguments {
    job: Job,
    /// Searched in order for each model file. Downloading and removing are for the first.
    models: Vec<PathBuf>,
    picks: Picks,
}

fn arguments(mut given: impl Iterator<Item = OsString>) -> Option<Arguments> {
    let (mut job, mut models, mut say) = (None, Vec::new(), None);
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
        } else if argument == "--say" {
            say = Some(PathBuf::from(given.next()?));
        } else if job.is_none() {
            job = Some(match argument.to_str() {
                Some("--list") => Job::List,
                Some("--fetch") => Job::Fetch,
                Some("--check") => Job::Check { say: None },
                Some("--remove") => Job::Remove,
                Some(flag) if flag.starts_with("--") => return None,
                _ => Job::Serve(PathBuf::from(argument)),
            });
        } else {
            return None;
        }
    }
    let job = match (job?, say) {
        (Job::Check { .. }, say) => Job::Check { say },
        (job, None) => job,
        (_, Some(_)) => return None,
    };
    Some(Arguments {
        job,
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
) -> Result<(server::Engines, String), (&'static str, String)> {
    let chosen = models::choose(dirs, picks).map_err(|error| ("models", error.to_string()))?;
    let of = |model: &str, error: &dyn std::fmt::Display| format!("model {model}: {error}");
    let ear = ears::load(&chosen.ears.adapter)
        .map_err(|error| ("models", of(&chosen.ears.name, &error)))?;
    let recogniser = words::load(runtime, &chosen.words.adapter, &chosen.words.files)
        .map_err(|error| ("recognition", of(&chosen.words.name, &error)))?;
    let backup = chosen
        .backup
        .map(|model| {
            words::load(runtime, &model.adapter, &model.files)
                .map_err(|error| ("recognition", of(&model.name, &error)))
        })
        .transpose()?;
    let voiced = voice_for(runtime, chosen.voice, chosen.spare_voice)?;
    tracing::info!(voice = %voiced.why, "voice chosen");
    let engines = server::Engines {
        ear,
        recogniser,
        backup,
        speaker: voiced.speaker,
        ears_name: chosen.ears.name,
        words_name: chosen.words.name,
        voice_name: voiced.name,
    };
    Ok((engines, voiced.why))
}

/// How much faster than it is spoken the better voice has to be made, and on how much memory.
const FAST_ENOUGH: f64 = 1.3;
const ENOUGH_MEMORY: u64 = 12 << 30;

/// The voice that runs, and in words which it is and why, for `check`.
struct Voiced {
    speaker: Box<dyn voice::Speaker>,
    name: String,
    why: String,
}

/// The chosen voice, or the spare one where the chosen one doesn't load or can't keep up. A voice
/// asked for by name has no spare: it is used however fast it is, and holds each sentence back
/// until it is all there when it is too slow to be played as it comes.
fn voice_for(
    runtime: &words::Runtime,
    chosen: models::Model,
    spare: Option<models::Model>,
) -> Result<Voiced, (&'static str, String)> {
    let load = |model: &models::Model| {
        voice::load(runtime, &model.adapter, &model.files, &model.settings)
            .map_err(|error| ("synthesis", format!("model {}: {error}", model.name)))
    };
    let mut speaker = match load(&chosen) {
        Ok(speaker) => speaker,
        Err((what, line)) => {
            let Some(spare) = spare else {
                return Err((what, line));
            };
            tracing::warn!(line, "the other voice is used");
            return Ok(Voiced {
                speaker: load(&spare)?,
                why: format!("{}, because {} didn't load", spare.name, chosen.name),
                name: spare.name,
            });
        }
    };
    // The small voice is fast wherever this runs.
    if chosen.adapter != "chatterbox" {
        return Ok(Voiced {
            speaker,
            why: chosen.name.clone(),
            name: chosen.name,
        });
    }
    let pace = voice::pace(speaker.as_mut()).unwrap_or(0.0);
    let speed = format!("made at {pace:.2} times the speed it is spoken");
    if pace >= FAST_ENOUGH {
        return Ok(Voiced {
            speaker,
            why: format!("{}, {speed}", chosen.name),
            name: chosen.name,
        });
    }
    if let Some(spare) = spare {
        // Out of memory before the other goes in: a small computer can't hold both.
        drop(speaker);
        return Ok(Voiced {
            speaker: load(&spare)?,
            why: format!(
                "{}, because {} is too slow here: {speed}, and {FAST_ENOUGH} is needed",
                spare.name, chosen.name
            ),
            name: spare.name,
        });
    }
    speaker.hold_back();
    Ok(Voiced {
        speaker,
        why: format!(
            "{}, as you chose: {speed}, so each sentence starts only when all of it is there",
            chosen.name
        ),
        name: chosen.name,
    })
}

/// How much memory the computer has, where macOS says.
fn memory() -> Option<u64> {
    let said = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    String::from_utf8(said.stdout).ok()?.trim().parse().ok()
}

fn tell(line: &str) {
    // A terminal that has gone away is not a reason to stop.
    writeln!(std::io::stdout(), "{line}").ok();
}

/// Loads everything, and says a sentence into `say` as a WAV file.
fn check(dirs: &[PathBuf], picks: &Picks, say: Option<&Path>) -> Result<(), String> {
    let runtime = words::runtime().map_err(|error| error.to_string())?;
    let (mut engines, why) = load(&runtime, dirs, picks).map_err(|(_, line)| line)?;
    tell(&format!("voice: {why}"));
    say.map_or(Ok(()), |file| {
        voice::record(engines.speaker.as_mut(), "Doodle with me.", file)
            .map_err(|error| error.to_string())
    })
}

fn run(arguments: &Arguments) -> Result<(), String> {
    let Arguments { job, models, picks } = arguments;
    let small = picks.voice.is_none() && memory().is_some_and(|bytes| bytes < ENOUGH_MEMORY);
    let smaller;
    let picks = if small {
        smaller = models::for_a_small_computer(picks).map_err(|error| error.to_string())?;
        &smaller
    } else {
        picks
    };
    let ours = models.first().ok_or_else(|| Usage.to_string())?;
    let models = &models::with_extra(models);
    match job {
        Job::Serve(socket) => serve(socket, models, picks),
        Job::List => {
            for line in models::describe(models, picks).map_err(|error| error.to_string())? {
                tell(&line);
            }
            Ok(())
        }
        Job::Fetch => models::download(models::fetch::CURL, models, picks, &mut tell)
            .map_err(|error| error.to_string()),
        Job::Check { say } => {
            if small {
                tell(
                    "Chatterbox, the better voice, needs 12 GB of memory, so the smaller one is used.",
                );
            }
            check(models, picks, say.as_deref())
        }
        Job::Remove => {
            if let Some(left) = models::remove(ours).map_err(|error| error.to_string())? {
                tell(&left);
            }
            Ok(())
        }
    }
}

/// Loads the models and serves until the app goes away.
fn serve(path: &Path, models: &[PathBuf], picks: &Picks) -> Result<(), String> {
    let socket =
        UnixStream::connect(path).map_err(|error| format!("cannot connect to the app: {error}"))?;
    let report = socket
        .try_clone()
        .map_err(|error| format!("cannot use the socket: {error}"))?;
    let started = Instant::now();
    // Kept until the end: every model session runs in it.
    let runtime = words::runtime().map_err(|error| ("recognition", error.to_string()));
    let loaded = runtime
        .and_then(|runtime| load(&runtime, models, picks).map(|(engines, _)| (runtime, engines)));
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
            job: Job::Serve("s".into()),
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
    fn looking_after_the_models_takes_no_socket() {
        let job = |given: &[&str]| parse(given).map(|arguments| arguments.job);
        assert_eq!(job(&["--list", "--models", "m"]), Some(Job::List));
        assert_eq!(job(&["--fetch", "--models", "m"]), Some(Job::Fetch));
        assert_eq!(job(&["--remove", "--models", "m"]), Some(Job::Remove));
        assert_eq!(
            job(&["--check", "--say", "f", "--models", "m"]),
            Some(Job::Check {
                say: Some("f".into())
            })
        );
        assert_eq!(job(&["--list", "--say", "f", "--models", "m"]), None);
        assert_eq!(job(&["--shout", "--models", "m"]), None);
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
                backup: None,
                voice_fallback: None,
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
            let Ok((mut engines, _)) = loaded else { return };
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
            let Ok((mut engines, _)) = loaded else { return };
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
