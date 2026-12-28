//! The random numbers the decoder is given: each depends only on the seed, which input it is for
//! and where in the sound it falls. So a longer decoding starts from the same numbers as the
//! shorter one before it, and the same tokens always sound the same.

use super::graph::Spread;

/// A number that looks random, the same for the same question (`SplitMix64`'s last step).
const fn mixed(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// Between nought and one, never either end.
fn unit(bits: u32) -> f32 {
    let [_, high, middle, low] = bits.to_be_bytes();
    let whole = u32::from_be_bytes([0, high, middle, low >> 1 << 1]);
    let [_, a, b, c] = whole.to_be_bytes();
    let value = f32::from(a).mul_add(65_536.0, f32::from(u16::from_be_bytes([b, c])));
    (value + 1.0) / 16_777_218.0
}

/// The numbers for one input, `rows` by `length`, row after row.
pub(super) fn draw(
    seed: u64,
    input: usize,
    spread: Spread,
    rows: usize,
    length: usize,
) -> Vec<f32> {
    let input = u64::try_from(input).unwrap_or(0);
    (0..rows)
        .flat_map(|row| {
            let row = u64::try_from(row).unwrap_or(0);
            let start = mixed(mixed(seed ^ (input << 56)) ^ row);
            (0..length).map(move |at| {
                let at = u64::try_from(at).unwrap_or(0);
                let bits = mixed(start ^ at.wrapping_mul(0x2545_f491_4f6c_dd1d));
                let half = |bits: u64| unit(u32::try_from(bits).unwrap_or(0));
                let first = half(bits >> 32);
                match spread {
                    Spread::Uniform => first,
                    // Box and Muller.
                    Spread::Normal => {
                        let second = half(bits & 0xffff_ffff);
                        (-2.0 * first.ln()).sqrt() * (std::f32::consts::TAU * second).cos()
                    }
                }
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_longer_draw_begins_as_the_shorter_one_did() {
        let short = draw(3, 1, Spread::Normal, 2, 50);
        let long = draw(3, 1, Spread::Normal, 2, 80);
        assert_eq!(short.get(..50), long.get(..50));
        assert_eq!(short.get(50..), long.get(80..130));
        assert_ne!(short, draw(4, 1, Spread::Normal, 2, 50));
        assert_ne!(short, draw(3, 2, Spread::Normal, 2, 50));
    }

    #[test]
    fn the_numbers_are_spread_as_asked() {
        let mean = |of: &[f32]| of.iter().sum::<f32>() / 10_000.0;
        let normal = draw(1, 0, Spread::Normal, 1, 10_000);
        assert!(mean(&normal).abs() < 0.05);
        let squares: Vec<f32> = normal.iter().map(|n| n * n).collect();
        assert!((mean(&squares) - 1.0).abs() < 0.05);
        let uniform = draw(1, 0, Spread::Uniform, 1, 10_000);
        assert!((mean(&uniform) - 0.5).abs() < 0.02);
        assert!(uniform.iter().all(|u| (0.0..=1.0).contains(u)));
    }
}
