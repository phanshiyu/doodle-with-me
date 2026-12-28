//! How high a voice is: the middle pitch of the voiced parts of a sound at 24 kHz.

/// The sound is averaged in threes, which is plenty for a voice's pitch and nine times less work.
const RATE: f32 = 8_000.0;
/// Forty milliseconds, every ten.
const FRAME: usize = 320;
const HOP: usize = 80;
/// The longest and shortest periods looked for: 70 to 450 times a second.
const LONGEST: usize = 114;
const SHORTEST: usize = 17;
/// How alike a frame and itself one period later must be to count as voiced.
const VOICED: f32 = 0.6;
/// The first period this close to the best one wins, so that twice the period isn't taken for it.
const NEAR_BEST: f32 = 0.85;
/// Frames quieter than this share of the loudest one are left out.
const QUIET: f32 = 0.01;
/// Fewer voiced frames than this say nothing.
const ENOUGH: usize = 5;

/// The middle pitch in hertz, or nothing when too little of the sound is voiced.
pub(super) fn median(sound: &[f32]) -> Option<f32> {
    let slow: Vec<f32> = sound
        .as_chunks::<3>()
        .0
        .iter()
        .map(|three| three.iter().sum::<f32>() / 3.0)
        .collect();
    let frames = || slow.windows(FRAME + LONGEST + 1).step_by(HOP);
    let loudest = frames().map(energy_of_start).fold(0.0, f32::max);
    let mut pitches: Vec<f32> = frames()
        .filter(|frame| energy_of_start(frame) > loudest * QUIET)
        .filter_map(period)
        .map(|period| RATE / period)
        .collect();
    if pitches.len() < ENOUGH {
        return None;
    }
    pitches.sort_by(f32::total_cmp);
    pitches.get(pitches.len() / 2).copied()
}

/// How far apart two pitches are, in semitones, either way.
pub(super) fn semitones(one: f32, other: f32) -> f32 {
    (12.0 * (one / other).log2()).abs()
}

fn dot(one: &[f32], other: &[f32]) -> f32 {
    one.iter().zip(other).map(|(a, b)| a * b).sum()
}

fn energy_of_start(frame: &[f32]) -> f32 {
    let start = frame.get(..FRAME).unwrap_or_default();
    dot(start, start)
}

/// How many samples one period of this frame is, if it has one.
fn period(frame: &[f32]) -> Option<f32> {
    let start = frame.get(..FRAME)?;
    let energy = dot(start, start);
    // One lag more on each side, to tell a peak and to place it between samples.
    let alike: Vec<f32> = (SHORTEST - 1..=LONGEST + 1)
        .map_while(|lag| {
            let later = frame.get(lag..)?.get(..FRAME)?;
            let both = (energy * dot(later, later)).sqrt();
            Some(if both > 0.0 {
                dot(start, later) / both
            } else {
                0.0
            })
        })
        .collect();
    let peaks = || {
        alike.windows(3).zip(SHORTEST..).filter_map(|(three, lag)| {
            let &[before, here, after] = three else {
                return None;
            };
            (here >= before && here > after).then_some((lag, before, here, after))
        })
    };
    let best = peaks().map(|(_, _, here, _)| here).fold(0.0, f32::max);
    if best < VOICED {
        return None;
    }
    let (lag, before, here, after) = peaks().find(|peak| peak.2 >= best * NEAR_BEST)?;
    let bend = 2.0f32.mul_add(-here, before) + after;
    let shift = if bend < 0.0 {
        0.5 * (before - after) / bend
    } else {
        0.0
    };
    Some(f32::from(u16::try_from(lag).ok()?) + shift)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of a made tone at 24 kHz: these overtones of the pitch, each half as loud as the
    /// one before.
    fn tone(hertz: f32, overtones: &[u16]) -> Vec<f32> {
        (0_u16..24_000)
            .map(|at| {
                let turns = f32::from(at) / 24_000.0 * hertz * std::f32::consts::TAU;
                overtones
                    .iter()
                    .zip([0.4, 0.2, 0.1])
                    .map(|(&overtone, loud)| loud * (turns * f32::from(overtone)).sin())
                    .sum()
            })
            .collect()
    }

    fn near(sound: &[f32], hertz: f32) -> bool {
        median(sound).is_some_and(|found| semitones(found, hertz) < 0.3)
    }

    #[test]
    fn a_made_tone_is_heard_at_its_pitch() {
        for hertz in [90.0, 190.0, 210.0, 330.0] {
            assert!(near(&tone(hertz, &[1]), hertz), "{hertz}");
            assert!(near(&tone(hertz, &[1, 2, 3]), hertz), "{hertz} with more");
        }
        // A voice's lowest part is often weak or missing; the pitch is still that of the whole.
        assert!(near(&tone(200.0, &[2, 3]), 200.0));
    }

    #[test]
    fn silence_and_a_click_have_no_pitch() {
        assert_eq!(median(&vec![0.0; 24_000]), None);
        let mut click = vec![0.0; 24_000];
        click.iter_mut().take(10).for_each(|sample| *sample = 0.9);
        assert_eq!(median(&click), None);
    }

    #[test]
    fn an_octave_is_twelve_semitones() {
        assert!((semitones(400.0, 200.0) - 12.0).abs() < 0.01);
        assert!((semitones(100.0, 200.0) - 12.0).abs() < 0.01);
    }
}
