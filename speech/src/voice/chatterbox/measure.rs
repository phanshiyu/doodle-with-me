//! How much the voice's pitch and brightness move from one sentence to another. A measurement,
//! run by hand: `DOODLE_CHATTERBOX=<the model's folder> DOODLE_PITCH=<a file to write> heavy
//! cargo test --release -p doodle-speech -- --ignored the_pitch_of_many_sentences`.

use std::path::Path;
use std::time::Instant;

use ort::session::RunOptions;

use super::{Chatterbox, Files, RATE, Stop, pitch};
use crate::sound::from_float;
use crate::voice::Speech;
use std::sync::Arc;

/// Forty of four words or fewer, the kind said on calls.
const SHORT: [&str; 40] = [
    "Sure, look.",
    "Good question.",
    "Yes, exactly.",
    "Right.",
    "Okay.",
    "Let me see.",
    "That works.",
    "Not quite.",
    "Go on.",
    "Fair enough.",
    "Makes sense.",
    "One moment.",
    "Here it is.",
    "I see.",
    "Good point.",
    "Why is that?",
    "Or does it?",
    "Almost there.",
    "Sounds good.",
    "Let's try it.",
    "No, not yet.",
    "Great.",
    "Now the database.",
    "What happens then?",
    "I'll draw it.",
    "Look at this.",
    "That's the problem.",
    "Two things here.",
    "Maybe both.",
    "Of course.",
    "Done.",
    "Same idea again.",
    "Is that clear?",
    "Nearly, yes.",
    "Start here.",
    "And the second?",
    "Much better.",
    "I think so.",
    "Hold that thought.",
    "Your turn.",
];

/// Twenty longer ones.
const LONG: [&str; 20] = [
    "The phone app calls the gateway first.",
    "Then it limits how often you can ask.",
    "Photos are big, so they go in separate storage.",
    "The database only keeps a short name for each one.",
    "Does that make sense so far, or shall I draw it?",
    "Now imagine somebody with a hundred million followers.",
    "We write the photo once and mix it in when people open the app.",
    "If one machine stops, the others carry on without it.",
    "The queue holds the work until something is free to do it.",
    "I would start with one server and measure before adding more.",
    "That cache saves a trip to the database almost every time.",
    "You can see the two paths meet again at the bottom.",
    "Reading is cheap here, but writing has to be done twice.",
    "Let me move this box so the arrows stop crossing.",
    "The second copy is there for the day the first one breaks.",
    "What would you do if the network went away for an hour?",
    "Each message gets a number, so nothing is counted twice.",
    "It is a bit slower, and a great deal easier to fix.",
    "Here is the part that usually surprises people the first time.",
    "So the answer is yes, as long as the list stays short.",
];

const SEEDS: u64 = 3;

/// The discrete Fourier transform of a power of two of samples.
fn transform(of: &[(f32, f32)]) -> Vec<(f32, f32)> {
    if of.len() < 2 {
        return of.to_vec();
    }
    let even: Vec<_> = of.iter().step_by(2).copied().collect();
    let odd: Vec<_> = of.iter().skip(1).step_by(2).copied().collect();
    let (even, odd) = (transform(&even), transform(&odd));
    let size = f32::from(u16::try_from(of.len()).unwrap_or(u16::MAX));
    let turned: Vec<(f32, f32)> = odd
        .iter()
        .zip(0_u16..)
        .map(|(&(re, im), k)| {
            let (sin, cos) = (-std::f32::consts::TAU * f32::from(k) / size).sin_cos();
            (re.mul_add(cos, -im * sin), re.mul_add(sin, im * cos))
        })
        .collect();
    let sum = even
        .iter()
        .zip(&turned)
        .map(|(a, b)| (a.0 + b.0, a.1 + b.1));
    let difference = even
        .iter()
        .zip(&turned)
        .map(|(a, b)| (a.0 - b.0, a.1 - b.1));
    sum.chain(difference).collect()
}

/// Where the weight of the sound's spectrum lies, in hertz, over its louder frames: the middle
/// frame's.
fn brightness(sound: &[f32]) -> Option<f32> {
    let energy = |frame: &[f32]| frame.iter().map(|s| s * s).sum::<f32>();
    let frames = || sound.as_chunks::<1024>().0.iter();
    let loudest = frames().map(|frame| energy(frame)).fold(0.0, f32::max);
    let mut middles: Vec<f32> = frames()
        .filter(|frame| energy(*frame) > loudest * 0.05)
        .map(|frame| {
            let windowed: Vec<(f32, f32)> = frame
                .iter()
                .zip(0_u16..)
                .map(|(&s, at)| {
                    let turn = std::f32::consts::TAU * f32::from(at) / 1024.0;
                    (s * 0.5f32.mul_add(-turn.cos(), 0.5), 0.0)
                })
                .collect();
            let (mut weighted, mut all) = (0.0, 0.0);
            for (bin, k) in transform(&windowed).iter().take(512).zip(0_u16..) {
                let loud = bin.0.hypot(bin.1);
                weighted += loud * f32::from(k) * 24_000.0 / 1024.0;
                all += loud;
            }
            weighted / all
        })
        .collect();
    middles.sort_by(f32::total_cmp);
    middles.get(middles.len() / 2).copied()
}

#[test]
#[ignore = "needs the model files; a measurement"]
fn the_pitch_of_many_sentences() {
    let (Some(folder), Some(into)) = (
        option_env!("DOODLE_CHATTERBOX"),
        option_env!("DOODLE_PITCH"),
    ) else {
        return;
    };
    let folder = Path::new(folder);
    let runtime = ort::init().build();
    assert!(runtime.is_ok());
    let Ok(runtime) = runtime else { return };
    let loaded = Chatterbox::load(
        &runtime,
        &Files {
            language: &folder.join("language_model_q4f16.onnx"),
            embed: &folder.join("embed_tokens_q4f16.onnx"),
            decoder: &folder.join("conditional_decoder_q4f16.onnx"),
            tokenizer: &folder.join("tokenizer.json"),
        },
    );
    assert!(loaded.is_ok(), "{:?}", loaded.err());
    let Ok(mut speaker) = loaded else { return };
    assert_eq!(RATE, 24_000);
    let options = || RunOptions::new().map(Arc::new);
    let (Ok(writer), Ok(decoder)) = (options(), options()) else {
        return;
    };
    let stop = Stop { writer, decoder };
    let mut rows = String::from("kind\tseed\tms\thertz\tbright\ttext\n");
    for (kind, lines) in [("short", &SHORT[..]), ("long", &LONG[..])] {
        for (seed, text) in (0..SEEDS).flat_map(|seed| lines.iter().map(move |&t| (seed, t))) {
            let mut sentence = speaker.sentence(text);
            sentence.seed = sentence.seed.wrapping_add(seed.wrapping_mul(1_000_003));
            let started = Instant::now();
            let said = speaker.whole(&sentence, &stop, &|| false);
            assert!(said.is_ok(), "{text}");
            let Ok((_, sound)) = said else { return };
            let ms = started.elapsed().as_millis();
            let hertz = pitch::median(&sound).unwrap_or(0.0);
            let bright = brightness(&sound).unwrap_or(0.0);
            let row = format!("{kind}\t{seed}\t{ms}\t{hertz:.1}\t{bright:.0}\t{text}\n");
            rows.push_str(&row);
            assert!(std::fs::write(into, &rows).is_ok());
        }
    }
}

/// Ten more long ones, for the joins.
const MORE: [&str; 10] = [
    "First the request arrives, then it waits its turn in the queue.",
    "I can draw both ways next to each other so you can compare them.",
    "The trouble starts when two people change the same thing at once.",
    "Think of it as a notebook that every machine is allowed to read.",
    "When the list grows past a few thousand, this gets slow quickly.",
    "That arrow should point the other way, because the worker asks first.",
    "We could copy the data every night and keep a week of copies.",
    "Most of the time nobody notices, until the busiest day of the year.",
    "Before we go on, is there a part you want me to explain again?",
    "Nothing is lost here, it only arrives a little later than usual.",
];

/// Four hundred milliseconds.
const BESIDE: usize = 9_600;

/// How far the pitch and the brightness move across this place: semitones, and a share.
fn moved(sound: &[i16], at: usize) -> Option<(f32, f32)> {
    let heard = crate::sound::to_float(sound);
    let before = heard.get(at.checked_sub(BESIDE)?..at)?;
    let after = heard.get(at..at.checked_add(BESIDE)?)?;
    let pitched = pitch::semitones(pitch::median(before)?, pitch::median(after)?);
    let bright = (brightness(after)? / brightness(before)?).ln().abs();
    Some((pitched, bright))
}

/// A 16-bit mono WAV file.
fn wav(samples: &[i16]) -> Vec<u8> {
    let data = u32::try_from(samples.len().saturating_mul(2)).unwrap_or(0);
    let mut file = b"RIFF".to_vec();
    file.extend(data.saturating_add(36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend(1_u16.to_le_bytes());
    file.extend(1_u16.to_le_bytes());
    file.extend(RATE.to_le_bytes());
    file.extend(RATE.saturating_mul(2).to_le_bytes());
    file.extend(2_u16.to_le_bytes());
    file.extend(16_u16.to_le_bytes());
    file.extend(b"data");
    file.extend(data.to_le_bytes());
    file.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    file
}

/// The model in `DOODLE_CHATTERBOX`, and options nothing stops.
fn loaded() -> Option<(Chatterbox, Stop)> {
    let folder = Path::new(option_env!("DOODLE_CHATTERBOX")?);
    let runtime = ort::init().build().ok()?;
    let speaker = Chatterbox::load(
        &runtime,
        &Files {
            language: &folder.join("language_model_q4f16.onnx"),
            embed: &folder.join("embed_tokens_q4f16.onnx"),
            decoder: &folder.join("conditional_decoder_q4f16.onnx"),
            tokenizer: &folder.join("tokenizer.json"),
        },
    );
    assert!(speaker.is_ok(), "{:?}", speaker.as_ref().err());
    let options = || RunOptions::new().map(Arc::new).ok();
    let stop = Stop {
        writer: options()?,
        decoder: options()?,
    };
    Some((speaker.ok()?, stop))
}

/// Long sentences streamed, with fresh noise for every decoding and then with the same: how far the
/// voice moves across each join, across places inside one decoding, and between two decodings of the
/// stretch before a join. `DOODLE_PITCH` is a folder
/// here, which also gets the sounds.
#[test]
#[ignore = "needs the model files; a measurement"]
fn the_joins_of_long_sentences() {
    let Some(into) = option_env!("DOODLE_PITCH").map(Path::new) else {
        return;
    };
    let Some((mut speaker, stop)) = loaded() else {
        return;
    };
    let mut rows = String::from("noise\twhere\tsentence\tat\tsemitones\tbright\n");
    for (noise, drifting) in [("fresh", true), ("fixed", false)] {
        speaker.decoder.drifting = drifting;
        for (number, text) in LONG.iter().chain(&MORE).enumerate() {
            if !drifting {
                speaker.decoder.seed = super::model::NOISE_SEED;
            }
            let sentence = speaker.sentence(text);
            let mut sound: Vec<i16> = Vec::new();
            let mut joins = Vec::new();
            let said = speaker.flowing(&sentence, text, &stop, &|| false, &mut |part| {
                if let Speech::Sound(part) = part {
                    if !sound.is_empty() && !part.is_empty() {
                        joins.push(sound.len());
                    }
                    sound.extend(part);
                }
            });
            assert!(said.is_ok(), "{text}");
            let file = into.join(format!("{noise}-{number}.wav"));
            assert!(std::fs::write(file, wav(&sound)).is_ok());
            for &at in &joins {
                if let Some((pitched, bright)) = moved(&sound, at) {
                    let row = format!("{noise}\tjoin\t{number}\t{at}\t{pitched:.2}\t{bright:.3}\n");
                    rows.push_str(&row);
                }
            }
            // The same tokens in one piece, at places spread over it where there is no join.
            let tokens = speaker.whole(&sentence, &stop, &|| false);
            assert!(tokens.is_ok(), "{text}");
            let Ok((tokens, whole)) = tokens else { return };
            // The stretch before a join as two decodings have it: the one that was played, and the
            // longer one that takes over from it.
            let mut upto = 30;
            while upto < tokens.len() {
                let longer = upto.saturating_add(25).min(tokens.len());
                let mut decoded = |count| {
                    let part = tokens.get(..count).unwrap_or_default();
                    speaker.decoder.sound(&speaker.voice, part, &stop.decoder)
                };
                let (Ok(short), Ok(long)) = (decoded(upto), decoded(longer)) else {
                    return;
                };
                let join = short.len().saturating_sub(4_800);
                let beside =
                    |sound: &[f32]| pitch::median(sound.get(join.checked_sub(BESIDE)?..join)?);
                if let (Some(one), Some(other)) = (beside(&short), beside(&long)) {
                    let pitched = pitch::semitones(one, other);
                    let row = format!("{noise}\tagain\t{number}\t{join}\t{pitched:.2}\t0\n");
                    rows.push_str(&row);
                }
                upto = longer;
            }
            let whole = from_float(&whole);
            let room = whole.len().saturating_sub(BESIDE.saturating_mul(2));
            for place in 1..=6_usize {
                let at = BESIDE.saturating_add(room.saturating_mul(place) / 7);
                if let Some((pitched, bright)) = moved(&whole, at) {
                    let row =
                        format!("{noise}\tinside\t{number}\t{at}\t{pitched:.2}\t{bright:.3}\n");
                    rows.push_str(&row);
                }
            }
            assert!(std::fs::write(into.join("joins.tsv"), &rows).is_ok());
        }
    }
}

/// Noise seeds to choose from.
const NOISES: u64 = 20;

/// The same tokens of the forty short and twenty long sentences, decoded with each noise seed.
/// `DOODLE_PITCH` is a folder here, which also gets the sounds.
#[test]
#[ignore = "needs the model files; a measurement"]
fn the_noise_seeds() {
    let Some(into) = option_env!("DOODLE_PITCH").map(Path::new) else {
        return;
    };
    let Some((mut speaker, stop)) = loaded() else {
        return;
    };
    let mut written = Vec::new();
    for text in SHORT.iter().chain(&LONG) {
        let sentence = speaker.sentence(text);
        let mut tokens = Vec::new();
        let said = speaker.writer.write(
            &speaker.voice,
            &sentence.ids,
            sentence.seed,
            sentence.limit,
            &stop.writer,
            &mut |token| {
                tokens.push(token);
                true
            },
        );
        assert!(said.is_ok(), "{text}");
        written.push((sentence.words, *text, tokens));
    }
    let mut rows = String::from("noise\tsentence\twords\thertz\tbright\ttext\n");
    for noise in 0..NOISES {
        speaker.decoder.seed = noise;
        for (number, (words, text, tokens)) in written.iter().enumerate() {
            let sound = speaker.decoder.sound(&speaker.voice, tokens, &stop.decoder);
            assert!(sound.is_ok(), "{text}");
            let Ok(sound) = sound else { return };
            let hertz = pitch::median(&sound).unwrap_or(0.0);
            let bright = brightness(&sound).unwrap_or(0.0);
            let row = format!("{noise}\t{number}\t{words}\t{hertz:.1}\t{bright:.0}\t{text}\n");
            rows.push_str(&row);
            let file = into.join(format!("{noise}-{number}.wav"));
            assert!(std::fs::write(file, wav(&from_float(&sound))).is_ok());
        }
        assert!(std::fs::write(into.join("seeds.tsv"), &rows).is_ok());
    }
}
