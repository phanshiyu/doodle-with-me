//! The 512-point FFT both front ends use.

use std::f32::consts::PI;

/// FFT length: the next power of two above a 25 ms window at 16 kHz.
pub(super) const FFT_LEN: usize = 512;

#[derive(Debug)]
pub(super) struct Fft {
    /// For each FFT input position, the sample it takes (bit-reversed order).
    order: Vec<usize>,
    /// `exp(-2 pi i k / FFT_LEN)` for `k < FFT_LEN / 2`, as (cos, sin) pairs.
    twiddles: Vec<(f32, f32)>,
}

impl Fft {
    pub(super) fn new() -> Self {
        Self {
            order: bit_reversal(),
            twiddles: twiddles(),
        }
    }

    /// The power spectrum of `frame`, zeros after its end. `re` and `im` hold `FFT_LEN` numbers
    /// each, and bins `0..=FFT_LEN / 2` of the power are left in `re`.
    pub(super) fn power(&self, frame: &[f32], re: &mut [f32], im: &mut [f32]) {
        for (slot, source) in re.iter_mut().zip(&self.order) {
            *slot = frame.get(*source).copied().unwrap_or(0.0);
        }
        im.fill(0.0);
        let mut size = 2_usize;
        while size <= FFT_LEN {
            let half = size / 2;
            let stride = FFT_LEN.checked_div(size).unwrap_or(1);
            for (re_block, im_block) in re.chunks_exact_mut(size).zip(im.chunks_exact_mut(size)) {
                let (re_low, re_high) = re_block.split_at_mut(half);
                let (im_low, im_high) = im_block.split_at_mut(half);
                let pairs = re_low
                    .iter_mut()
                    .zip(im_low.iter_mut())
                    .zip(re_high.iter_mut().zip(im_high.iter_mut()));
                for (((a_re, a_im), (b_re, b_im)), (cos, sin)) in
                    pairs.zip(self.twiddles.iter().step_by(stride))
                {
                    let t_re = *b_re * cos - *b_im * sin;
                    let t_im = *b_re * sin + *b_im * cos;
                    *b_re = *a_re - t_re;
                    *b_im = *a_im - t_im;
                    *a_re += t_re;
                    *a_im += t_im;
                }
            }
            size = size.saturating_mul(2);
        }
        for (power, imaginary) in re.iter_mut().zip(im.iter()).take(FFT_LEN / 2 + 1) {
            *power = f32::mul_add(*power, *power, imaginary * imaginary);
        }
    }
}

/// Input order of an in-place radix-2 FFT: position `k` reads the sample whose index is `k` with
/// its 9 bits reversed.
fn bit_reversal() -> Vec<usize> {
    let bits = FFT_LEN.trailing_zeros();
    (0..FFT_LEN)
        .map(|k| {
            k.reverse_bits()
                .checked_shr(usize::BITS.saturating_sub(bits))
                .unwrap_or(0)
        })
        .collect()
}

fn twiddles() -> Vec<(f32, f32)> {
    (0..FFT_LEN / 2)
        .map(|k| {
            let k = f32::from(u16::try_from(k).unwrap_or(u16::MAX));
            let angle = -2.0 * PI * k / 512.0;
            (angle.cos(), angle.sin())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pure_tone_lands_in_its_bin() {
        // 1000 Hz at 16 kHz is bin 32 of 512.
        let tone: Vec<f32> = (0..FFT_LEN)
            .map(|n| (2.0 * PI * 32.0 * f32::from(u16::try_from(n).unwrap_or(0)) / 512.0).sin())
            .collect();
        let (mut re, mut im) = (vec![0.0; FFT_LEN], vec![0.0; FFT_LEN]);
        Fft::new().power(&tone, &mut re, &mut im);
        let loudest = re
            .iter()
            .take(FFT_LEN / 2 + 1)
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| index);
        assert_eq!(loudest, Some(32));
    }
}
