//! How loud the microphone has been, as numbers for the log. Never sound itself.

/// Samples per report: 10 seconds.
const EVERY: u64 = 160_000;

/// What one report says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Report {
    /// The mean loudness, 0 to 32,768.
    pub(super) rms: u64,
    /// The loudest single sample, 0 to 32,768.
    pub(super) peak: u32,
}

#[derive(Debug, Default)]
pub(super) struct Level {
    squares: u64,
    count: u64,
    peak: u32,
}

impl Level {
    /// Takes in sound, and gives a report for each 10 seconds of it.
    pub(super) fn add(&mut self, samples: &[i16]) -> Option<Report> {
        for sample in samples {
            let size = u32::from(sample.unsigned_abs());
            self.peak = self.peak.max(size);
            self.squares = self
                .squares
                .saturating_add(u64::from(size).saturating_mul(u64::from(size)));
        }
        self.count = self
            .count
            .saturating_add(u64::try_from(samples.len()).unwrap_or(0));
        if self.count < EVERY {
            return None;
        }
        let report = Report {
            rms: self.squares.checked_div(self.count).unwrap_or(0).isqrt(),
            peak: self.peak,
        };
        *self = Self::default();
        Some(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reports_every_ten_seconds_with_numbers_only() {
        let mut level = Level::default();
        let quiet = vec![100_i16; 16_000];
        for _ in 0..9 {
            assert_eq!(level.add(&quiet), None);
        }
        assert_eq!(
            level.add(&quiet),
            Some(Report {
                rms: 100,
                peak: 100
            })
        );
        // Then it starts again.
        assert_eq!(level.add(&quiet), None);
    }

    #[test]
    fn the_peak_and_the_mean_are_not_the_same_thing() {
        let mut level = Level::default();
        let mut sound = vec![0_i16; 160_000];
        if let Some(first) = sound.first_mut() {
            *first = i16::MIN;
        }
        let report = level.add(&sound);
        assert_eq!(report.map(|r| r.peak), Some(32_768));
        assert!(report.is_some_and(|r| r.rms < 100));
    }
}
