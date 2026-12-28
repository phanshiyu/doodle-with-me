//! Which sound to read for words, and when. No model and no clock: times are counts of samples.
//!
//! The sound of a remark is kept until the app says it used the words, and every time it goes
//! quiet all of it is read again, so the model hears whole sentences. While somebody talks, only
//! what they said since the last pause is read, which stays quick.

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
/// A remark longer than this stops growing at its last pause: what came before has had its final
/// reading, and the next ones start there. Readings take longer the more there is to read.
const LONG_MS: u64 = 20_000;

/// A stretch of sound to read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Job {
    pub(crate) from_ms: u64,
    pub(crate) until_ms: u64,
    pub(crate) settled: bool,
    /// Where the stretch lies in the kept sound.
    pub(crate) samples: std::ops::Range<usize>,
}

/// The sound since the last words were used.
#[derive(Debug, Default)]
pub(crate) struct Listening {
    audio: Vec<i16>,
    /// Samples received before `audio` begins.
    dropped: u64,
    talking: bool,
    /// Where the speech not yet used began.
    speech_from_ms: Option<u64>,
    /// Where the talking since the last pause began.
    stretch_from_ms: u64,
    /// Where the last pause began.
    pause_ms: Option<u64>,
    /// Where the last settled reading started.
    settled_from_ms: u64,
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

    pub(crate) fn audio(&mut self, samples: &[i16]) {
        self.audio.extend_from_slice(samples);
        // Sound is about to be dropped from the front, so what a pause has settled goes first.
        if self
            .speech_from_ms
            .is_some_and(|from| self.now_ms().saturating_sub(from) > LIMIT_MS)
        {
            self.settle_at_pause();
        }
        let keep = if self.speech_from_ms.is_some() {
            LIMIT_MS
        } else {
            IDLE_MS
        };
        self.forget_before(self.now_ms().saturating_sub(keep));
    }

    /// The sound of a job.
    pub(crate) fn samples(&self, job: &Job) -> &[i16] {
        self.audio.get(job.samples.clone()).unwrap_or_default()
    }

    pub(crate) const fn talking(&mut self, at_ms: u64) {
        self.talking = true;
        self.stretch_from_ms = at_ms;
        self.read_at_ms = at_ms;
        match self.speech_from_ms {
            None => self.speech_from_ms = Some(at_ms),
            Some(from) if at_ms.saturating_sub(from) > LONG_MS => self.settle_at_pause(),
            Some(_) => {}
        }
    }

    /// Starts the next readings at the last pause, if there was one since they started.
    const fn settle_at_pause(&mut self) {
        if let (Some(from), Some(pause)) = (self.speech_from_ms, self.pause_ms)
            && pause > from
        {
            self.speech_from_ms = Some(pause);
        }
    }

    /// The settled reading that follows a `quiet`.
    pub(crate) fn quiet(&mut self, at_ms: u64) -> Job {
        self.talking = false;
        let job = self.job(at_ms, true);
        self.settled_from_ms = job.from_ms;
        self.pause_ms = Some(at_ms);
        job
    }

    /// A reading of speech still going on, when enough of it is new.
    pub(crate) fn partial(&mut self) -> Option<Job> {
        let now = self.now_ms();
        let age = now.saturating_sub(self.speech_from_ms.unwrap_or(now));
        let again = if age < NEW_MS { EARLY_MS } else { AGAIN_MS };
        let due = self.talking && now.saturating_sub(self.read_at_ms) >= again;
        due.then(|| self.job(now, false))
    }

    fn job(&mut self, until_ms: u64, settled: bool) -> Job {
        self.read_at_ms = until_ms;
        // With the speech already used, there is nothing left to read.
        let speech_from = self.speech_from_ms.map(|from| {
            if settled {
                from
            } else {
                from.max(self.stretch_from_ms)
            }
        });
        let from_ms = speech_from.unwrap_or(until_ms);
        let end = if settled {
            until_ms.saturating_add(AFTER_MS)
        } else {
            until_ms
        };
        // Not back into what was said before the last pause, unless the reading begins there.
        let samples = speech_from.map_or(0..0, |from| {
            let after_pause = self
                .pause_ms
                .filter(|pause| *pause <= from)
                .map_or(0, |pause| pause.saturating_add(AFTER_MS));
            let start = from.saturating_sub(BEFORE_MS).max(after_pause.min(from));
            self.index(start)..self.index(end)
        });
        Job {
            from_ms: from_ms.min(until_ms),
            until_ms,
            settled,
            samples,
        }
    }

    /// The words up to `until_ms` have been used.
    ///
    /// The app may say so after a later pause has been read with those words in it, a reading it
    /// will ignore. That pause is then read again without them.
    pub(crate) fn taken(&mut self, until_ms: u64) -> Option<Job> {
        self.forget_before(until_ms);
        self.speech_from_ms = match self.speech_from_ms {
            _ if self.talking => Some(until_ms),
            // Speech after the used words is still to be handed on.
            Some(_) if self.read_at_ms > until_ms => Some(until_ms),
            _ => None,
        };
        self.stretch_from_ms = self.stretch_from_ms.max(until_ms);
        let pause = self
            .pause_ms
            .filter(|pause| *pause > until_ms && self.settled_from_ms < until_ms)?;
        let read_at_ms = self.read_at_ms;
        let job = self.job(pause, true);
        self.read_at_ms = read_at_ms;
        self.settled_from_ms = job.from_ms;
        Some(job)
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

    /// Talks from `from` to `to`, with the sound arriving as it goes.
    fn say(listening: &mut Listening, from: u64, to: u64) -> Job {
        hear(
            listening,
            usize::try_from(from.saturating_sub(listening.now_ms())).unwrap_or(0),
        );
        listening.talking(from);
        hear(
            listening,
            usize::try_from(to.saturating_sub(from)).unwrap_or(0),
        );
        listening.quiet(to)
    }

    #[test]
    fn a_pause_does_not_cut_what_is_read_at_the_next_quiet() {
        let mut listening = Listening::default();
        say(&mut listening, 0, 1_000);
        hear(&mut listening, 500);
        listening.talking(1_500);
        hear(&mut listening, 500);
        let partial = listening.partial();
        // While talking, only what was said since the pause.
        assert!(matches!(
            partial,
            Some(Job {
                from_ms: 1_500,
                until_ms: 2_000,
                ..
            })
        ));
        assert_eq!(
            partial.map(|job| listening.samples(&job).len()),
            Some((2_000 - 1_200) * 16)
        );
        let job = listening.quiet(2_000);
        assert_eq!((job.from_ms, job.until_ms), (0, 2_000));
        assert_eq!(listening.samples(&job).len(), 2_000 * 16);
    }

    #[test]
    fn a_pause_read_with_words_since_taken_is_read_again() {
        let mut listening = Listening::default();
        say(&mut listening, 0, 1_000);
        say(&mut listening, 1_700, 2_500);
        let again = listening.taken(1_000);
        assert!(matches!(
            again,
            Some(Job {
                from_ms: 1_000,
                until_ms: 2_500,
                settled: true,
                ..
            })
        ));
        assert_eq!(listening.taken(2_500), None, "nothing of it is left");
    }

    #[test]
    fn a_long_remark_is_read_from_its_last_pause() {
        let mut listening = Listening::default();
        say(&mut listening, 0, 12_000);
        assert_eq!(say(&mut listening, 12_400, 19_000).from_ms, 0);
        assert_eq!(say(&mut listening, 20_500, 24_000).from_ms, 19_000);
        assert_eq!(say(&mut listening, 24_500, 26_000).from_ms, 19_000);
    }

    #[test]
    fn a_stretch_that_would_overflow_leaves_the_settled_part_behind() {
        let mut listening = Listening::default();
        say(&mut listening, 0, 18_000);
        let job = say(&mut listening, 19_000, 45_000);
        assert_eq!(job.from_ms, 18_000);
        assert_eq!(listening.samples(&job).len(), 27_000 * 16);
    }
}
