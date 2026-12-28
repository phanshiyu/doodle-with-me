//! Which sound to read for words, and when. No model and no clock: times are counts of samples.

/// 16 kHz microphone samples per millisecond.
const PER_MS: u64 = 16;
/// Sound kept from before the talking was noticed, so the first syllable is not lost.
const BEFORE_MS: u64 = 300;
/// Sound kept while nobody talks.
const IDLE_MS: u64 = 800;
/// Sound read past the end of speech, for a last soft consonant.
const AFTER_MS: u64 = 150;
/// How much new sound it takes to read again while somebody talks.
const AGAIN_MS: u64 = 300;
/// The same while the talking is new. Stopping the agent waits for the first words, so they are
/// asked for sooner.
const EARLY_MS: u64 = 200;
/// How long the talking counts as new.
const NEW_MS: u64 = 800;
/// The longest stretch kept. Older sound is dropped.
const LIMIT_MS: u64 = 30_000;

/// A stretch of sound to read.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Job {
    pub(super) from_ms: u64,
    pub(super) until_ms: u64,
    pub(super) settled: bool,
    /// Where the stretch lies in the kept sound.
    pub(super) samples: std::ops::Range<usize>,
}

/// The sound since the last words were used.
#[derive(Debug, Default)]
pub(super) struct Listening {
    audio: Vec<i16>,
    /// Samples received before `audio` begins.
    dropped: u64,
    talking: bool,
    /// Where the speech not yet used began.
    speech_from_ms: Option<u64>,
    read_at_ms: u64,
}

impl Listening {
    fn now_ms(&self) -> u64 {
        let kept = u64::try_from(self.audio.len()).unwrap_or(u64::MAX);
        self.dropped.saturating_add(kept) / PER_MS
    }

    fn index(&self, ms: u64) -> usize {
        let sample = ms.saturating_mul(PER_MS).saturating_sub(self.dropped);
        usize::try_from(sample).map_or(self.audio.len(), |at| at.min(self.audio.len()))
    }

    fn forget_before(&mut self, ms: u64) {
        let cut = self.index(ms);
        self.audio.drain(..cut);
        self.dropped = self
            .dropped
            .saturating_add(u64::try_from(cut).unwrap_or(u64::MAX));
    }

    pub(super) fn audio(&mut self, samples: &[i16]) {
        self.audio.extend_from_slice(samples);
        let keep = if self.speech_from_ms.is_some() {
            LIMIT_MS
        } else {
            IDLE_MS
        };
        self.forget_before(self.now_ms().saturating_sub(keep));
    }

    /// The sound of a job.
    pub(super) fn samples(&self, job: &Job) -> &[i16] {
        self.audio.get(job.samples.clone()).unwrap_or_default()
    }

    pub(super) const fn talking(&mut self, at_ms: u64) {
        self.talking = true;
        if self.speech_from_ms.is_none() {
            self.speech_from_ms = Some(at_ms);
            self.read_at_ms = at_ms;
        }
    }

    /// The settled reading that follows a `quiet`.
    pub(super) fn quiet(&mut self, at_ms: u64) -> Job {
        self.talking = false;
        self.job(at_ms, true)
    }

    /// A reading of speech still going on, when enough of it is new.
    pub(super) fn partial(&mut self) -> Option<Job> {
        let now = self.now_ms();
        let age = now.saturating_sub(self.speech_from_ms.unwrap_or(now));
        let again = if age < NEW_MS { EARLY_MS } else { AGAIN_MS };
        let due = self.talking && now.saturating_sub(self.read_at_ms) >= again;
        due.then(|| self.job(now, false))
    }

    fn job(&mut self, until_ms: u64, settled: bool) -> Job {
        self.read_at_ms = until_ms;
        // With the speech already used, there is nothing left to read.
        let from_ms = self.speech_from_ms.unwrap_or(until_ms);
        let end = if settled {
            until_ms.saturating_add(AFTER_MS)
        } else {
            until_ms
        };
        let samples = self.speech_from_ms.map_or(0..0, |from| {
            self.index(from.saturating_sub(BEFORE_MS))..self.index(end)
        });
        Job {
            from_ms: from_ms.min(until_ms),
            until_ms,
            settled,
            samples,
        }
    }

    /// The words up to `until_ms` have been used.
    pub(super) fn taken(&mut self, until_ms: u64) {
        self.forget_before(until_ms);
        self.speech_from_ms = match self.speech_from_ms {
            _ if self.talking => Some(until_ms),
            // Speech after the used words is still to be handed on.
            Some(_) if self.read_at_ms > until_ms => Some(until_ms),
            _ => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(listening: &mut Listening, ms: usize) {
        listening.audio(&vec![0; ms.saturating_mul(16)]);
    }

    #[test]
    fn a_turn_is_read_from_just_before_it_began() {
        let mut listening = Listening::default();
        hear(&mut listening, 5_000);
        listening.talking(4_900);
        hear(&mut listening, 80);
        assert_eq!(listening.partial(), None);
        hear(&mut listening, 220);
        let partial = listening.partial();
        assert!(matches!(
            partial,
            Some(Job {
                from_ms: 4_900,
                until_ms: 5_300,
                settled: false,
                ..
            })
        ));
        assert_eq!(listening.partial(), None);
        hear(&mut listening, 400);
        let job = listening.quiet(5_500);
        assert_eq!(
            (job.from_ms, job.until_ms, job.settled),
            (4_900, 5_500, true)
        );
        // From 4600 ms to 5650 ms.
        assert_eq!(listening.samples(&job).len(), 1_050 * 16);
    }

    #[test]
    fn words_are_asked_for_sooner_while_the_talking_is_new() {
        let mut listening = Listening::default();
        listening.talking(0);
        let mut read_at = Vec::new();
        for ms in (20..=1_600).step_by(20) {
            hear(&mut listening, 20);
            if listening.partial().is_some() {
                read_at.push(ms);
            }
        }
        assert_eq!(read_at, [200, 400, 600, 900, 1_200, 1_500]);
    }

    #[test]
    fn used_words_are_not_read_again() {
        let mut listening = Listening::default();
        listening.talking(0);
        hear(&mut listening, 2_000);
        listening.quiet(1_800);
        listening.taken(1_800);
        hear(&mut listening, 1_000);
        listening.talking(2_900);
        hear(&mut listening, 500);
        let job = listening.quiet(3_300);
        assert_eq!((job.from_ms, job.until_ms), (2_900, 3_300));
    }

    #[test]
    fn words_not_taken_stay_part_of_the_next_reading() {
        let mut listening = Listening::default();
        listening.talking(0);
        hear(&mut listening, 1_000);
        listening.quiet(900);
        hear(&mut listening, 2_000);
        listening.talking(2_800);
        hear(&mut listening, 500);
        assert_eq!(listening.quiet(3_400).from_ms, 0);
    }

    #[test]
    fn taking_while_somebody_talks_keeps_the_rest() {
        let mut listening = Listening::default();
        listening.talking(0);
        hear(&mut listening, 3_000);
        listening.taken(2_000);
        assert_eq!(listening.quiet(2_900).from_ms, 2_000);
    }

    #[test]
    fn the_kept_sound_is_bounded() {
        let mut listening = Listening::default();
        hear(&mut listening, 10_000);
        assert_eq!(listening.audio.len(), 800 * 16);
        listening.talking(9_900);
        hear(&mut listening, 40_000);
        assert_eq!(listening.audio.len(), 30_000 * 16);
    }
}
