//! How much the voice's pitch and brightness move from one sentence to another. A measurement,
//! run by hand: `DOODLE_CHATTERBOX=<the model's folder> DOODLE_PITCH=<a file to write> heavy
//! cargo test --release -p doodle-speech -- --ignored the_pitch_of_many_sentences`.

use std::path::Path;
use std::time::Instant;

use ort::session::RunOptions;

use super::{Chatterbox, Files, RATE, Stop, pitch};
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
