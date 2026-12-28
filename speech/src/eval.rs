//! How well each speech to text model hears, with and without reading the whole remark again.
//! Run by `scripts/eval words`, which makes the clips and scores what this writes down.
//!
//! The sound goes through the real ears, the real choice of what to read and the real models, but
//! not through the threads or the socket, so the result is the same every time.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::ears::{self, Change};
use crate::models::{self, Picks};
use crate::server::listening::{Job, Listening};
use crate::voice::{self, Cancel, Speech};
use crate::words::{self, Recogniser};

/// 20 ms, as the microphone sends it.
const CHUNK: usize = 320;

/// What one clip came to.
#[derive(Default)]
struct Heard {
    /// The words the app would hold, by where their reading started.
    segments: Vec<(u64, String)>,
    /// How long each reading after a pause took.
    final_ms: Vec<u128>,
    first_partial_ms: Option<u128>,
}

/// The models that read: the one scored, and the one it falls back on.
struct Readers {
    first: Box<dyn Recogniser>,
    backup: Option<Box<dyn Recogniser>>,
}

fn read(words: &mut Readers, listening: &Listening, job: &Job) -> Option<(String, u128)> {
    let started = Instant::now();
    let spoken_ms = if job.settled {
        job.until_ms.saturating_sub(job.from_ms)
    } else {
        0
    };
    let other = words.backup.as_deref_mut();
    let samples = listening.samples(job);
    let heard = words::read(words.first.as_mut(), other, samples, spoken_ms).ok()?;
    Some((heard.text, started.elapsed().as_millis()))
}

/// Plays a clip to the ears. With `whole`, the sound is kept to the end of the clip, as the app
/// does for one remark; without it, each pause's words are taken at once.
fn play(words: &mut Readers, samples: &[i16], whole: bool) -> Option<Heard> {
    let mut ear = ears::load("silero").ok()?;
    let mut listening = Listening::default();
    let mut result = Heard::default();
    // A second of quiet on both sides: a microphone is open before anybody speaks, and the clip
    // has to be seen to end.
    let mut sound = vec![0; 16_000];
    sound.extend_from_slice(samples);
    sound.resize(sound.len().saturating_add(16_000), 0);
    for chunk in sound.chunks(CHUNK) {
        let changes = ear.hear(chunk);
        listening.audio(chunk);
        for change in changes {
            match change {
                Change::Talking { at_ms } => listening.talking(at_ms),
                Change::Quiet { at_ms } => {
                    let job = listening.quiet(at_ms);
                    let (text, ms) = read(words, &listening, &job)?;
                    result.final_ms.push(ms);
                    if !text.is_empty() {
                        result.segments.retain(|(from, _)| *from < job.from_ms);
                        result.segments.push((job.from_ms, text));
                    }
                    if !whole {
                        let again = listening.taken(at_ms);
                        assert!(again.is_none(), "nothing later has been read yet");
                    }
                }
            }
        }
        if result.first_partial_ms.is_none()
            && let Some(job) = listening.partial()
        {
            result.first_partial_ms = Some(read(words, &listening, &job)?.1);
        }
    }
    Some(result)
}

/// The samples of a 16 kHz mono 16 bit WAV.
fn wav(path: &Path) -> Option<Vec<i16>> {
    let bytes = std::fs::read(path).ok()?;
    let at = bytes.windows(4).position(|w| w == b"data")?;
    let body = bytes.get(at.checked_add(8)?..)?;
    Some(
        body.as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair))
            .collect(),
    )
}

/// `DOODLE_EVAL` names a folder with `clips.tsv` (`name<tab>wav path`) and `models.txt`, one model
/// per line; `results.tsv` is written there. `DOODLE_MODELS` names the model folders.
#[test]
#[ignore = "needs models and clips; run by scripts/eval words"]
fn every_model_hears_every_clip() {
    let (Some(folder), Some(given)) = (option_env!("DOODLE_EVAL"), option_env!("DOODLE_MODELS"))
    else {
        return;
    };
    let folder = Path::new(folder);
    let dirs: Vec<PathBuf> = given.split(':').map(PathBuf::from).collect();
    let lines = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap_or_default();
    let clips: Vec<(String, Vec<i16>)> = lines("clips.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(name, path)| Some((name.to_owned(), wav(Path::new(path))?)))
        .collect();
    assert_ne!(clips.len(), 0, "there are no clips");
    let runtime = words::runtime();
    assert!(runtime.is_ok());
    let Ok(runtime) = runtime else { return };
    let mut out = String::new();
    for name in lines("models.txt").lines() {
        let picks = Picks {
            words: Some(name.to_owned()),
            ..Picks::default()
        };
        let chosen = models::choose(&dirs, &picks);
        assert!(chosen.is_ok(), "{:?}", chosen.err());
        let Ok(chosen) = chosen else { return };
        let loaded = words::load(&runtime, &chosen.words.adapter, &chosen.words.files);
        assert!(loaded.is_ok(), "{:?}", loaded.err());
        let Ok(first) = loaded else { return };
        // As the speech process does it: SenseVoice has nothing to fall back on.
        let backup = chosen
            .backup
            .and_then(|model| words::load(&runtime, &model.adapter, &model.files).ok());
        let mut words = Readers { first, backup };
        for whole in [false, true] {
            for (clip, samples) in &clips {
                let Some(result) = play(&mut words, samples, whole) else {
                    continue;
                };
                let text: Vec<&str> = result.segments.iter().map(|(_, t)| t.as_str()).collect();
                let times: Vec<String> = result.final_ms.iter().map(ToString::to_string).collect();
                let written = writeln!(
                    out,
                    "{name}\t{}\t{clip}\t{}\t{}\t{}",
                    u8::from(whole),
                    text.join(" "),
                    times.join(","),
                    result.first_partial_ms.unwrap_or(0),
                );
                assert!(written.is_ok());
            }
            assert!(std::fs::write(folder.join("results.tsv"), &out).is_ok());
        }
    }
}

/// A 16 bit mono WAV file.
fn written(rate: u32, samples: &[i16]) -> Vec<u8> {
    let bytes = u32::try_from(samples.len().saturating_mul(2)).unwrap_or(u32::MAX);
    let mut file = b"RIFF".to_vec();
    file.extend(bytes.saturating_add(36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1_u16, 1].iter().flat_map(|v| v.to_le_bytes()));
    file.extend(rate.to_le_bytes());
    file.extend(rate.saturating_mul(2).to_le_bytes());
    file.extend([2_u16, 16].iter().flat_map(|v| v.to_le_bytes()));
    file.extend(b"data");
    file.extend(bytes.to_le_bytes());
    file.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    file
}

/// Says each line of `DOODLE_SAY/lines.txt` into a WAV beside it with the voice called
/// `chatterbox`, and writes what each took to `took.tsv`: the line's number, when its first sound
/// came, when its last did, how long the sound is and how long it would have run dry if played as
/// it came, all in milliseconds.
#[test]
#[ignore = "needs the model files; a measurement"]
fn the_voice_says_the_lines() {
    let (Some(folder), Some(given)) = (option_env!("DOODLE_SAY"), option_env!("DOODLE_MODELS"))
    else {
        return;
    };
    let folder = Path::new(folder);
    let dirs: Vec<PathBuf> = given.split(':').map(PathBuf::from).collect();
    let picks = Picks {
        voice: Some("chatterbox".to_owned()),
        ..Picks::default()
    };
    let chosen = models::choose(&dirs, &picks);
    assert!(chosen.is_ok(), "{:?}", chosen.err());
    let Ok(chosen) = chosen else { return };
    let runtime = words::runtime();
    assert!(runtime.is_ok());
    let Ok(runtime) = runtime else { return };
    let voice = chosen.voice;
    let started = Instant::now();
    let loaded = voice::load(&runtime, &voice.adapter, &voice.files, &voice.settings);
    assert!(loaded.is_ok(), "{:?}", loaded.err());
    let Ok(mut voice) = loaded else { return };
    let mut took = format!("load\t{}\n", started.elapsed().as_millis());
    let lines = std::fs::read_to_string(folder.join("lines.txt")).unwrap_or_default();
    for (number, line) in (100_u64..).zip(lines.lines()) {
        let started = Instant::now();
        let mut samples = Vec::new();
        let (mut first, mut dry) = (0, 0);
        let said = voice.say(number, line, &Cancel::default(), &mut |part| {
            if let Speech::Sound(sound) = part {
                let now = started.elapsed().as_millis();
                if samples.is_empty() {
                    first = now;
                }
                let played = u128::try_from(samples.len() / 24).unwrap_or(0);
                dry = dry.max(now.saturating_sub(first.saturating_add(played)));
                samples.extend(sound);
            }
        });
        assert!(said.is_ok(), "{line}: {said:?}");
        let row = format!(
            "{number}\t{first}\t{}\t{}\t{dry}\t{line}\n",
            started.elapsed().as_millis(),
            samples.len() / 24
        );
        took.push_str(&row);
        let wav = written(voice.rate(), &samples);
        assert!(std::fs::write(folder.join(format!("{number}.wav")), wav).is_ok());
    }
    assert!(std::fs::write(folder.join("took.tsv"), took).is_ok());
}
