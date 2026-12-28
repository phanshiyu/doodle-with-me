//! Keeps the sound of short sentences once made, so that an answer's opening words, "Sure, look.",
//! come at once while the long sentence after them is still being made. It is kept in memory only,
//! for one voice, within a limit and for a limited time, and goes when the process does.

use std::time::{Duration, Instant};

use doodle_speech_protocol::Word;

use super::{Cancel, Speaker, Speech, VoiceError, without_marks};

/// Sentences of this many words or fewer are kept.
const SHORT_WORDS: usize = 4;
/// The most sentences kept, the most sound of them together, and for how long.
const MOST_KEPT: usize = 48;
const MOST_SAMPLES: usize = 24_000 * 90;
const KEPT_FOR: Duration = Duration::from_hours(1);

/// What answers most often open with, made ahead in the quiet after a call starts.
pub(crate) const OPENERS: [&str; 20] = [
    "Sure, look.",
    "Good question.",
    "Sure.",
    "Yes.",
    "Right.",
    "Okay.",
    "Got it.",
    "Let me see.",
    "Let me check.",
    "Great question.",
    "Sure thing.",
    "Of course.",
    "Yes, exactly.",
    "Not quite.",
    "Good point.",
    "Here's the idea.",
    "Let's take a look.",
    "One moment.",
    "That makes sense.",
    "Good idea.",
];

struct Kept {
    text: String,
    words: Vec<Word>,
    length_ms: u64,
    sound: Vec<i16>,
    used: Instant,
}

/// A voice that remembers its short sentences.
pub(super) struct Remembering {
    inner: Box<dyn Speaker>,
    /// The one used longest ago comes first.
    kept: Vec<Kept>,
}

impl std::fmt::Debug for Remembering {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remembering").finish_non_exhaustive()
    }
}

impl Remembering {
    pub(super) fn new(inner: Box<dyn Speaker>) -> Self {
        Self {
            inner,
            kept: Vec::new(),
        }
    }

    fn keep(&mut self, kept: Kept) {
        self.kept.push(kept);
        let samples = |all: &[Kept]| all.iter().map(|k| k.sound.len()).sum::<usize>();
        while self.kept.len() > MOST_KEPT || samples(&self.kept) > MOST_SAMPLES {
            self.kept.remove(0);
        }
    }
}

fn short(text: &str) -> bool {
    let words = without_marks(text).split_whitespace().count();
    words <= SHORT_WORDS
}

impl Speaker for Remembering {
    fn rate(&self) -> u32 {
        self.inner.rate()
    }

    fn remembers(&self) -> bool {
        true
    }

    fn hold_back(&mut self) {
        self.inner.hold_back();
    }

    fn say(
        &mut self,
        sentence: u64,
        text: &str,
        cancel: &Cancel,
        out: &mut dyn FnMut(Speech),
    ) -> Result<(), VoiceError> {
        self.kept.retain(|kept| kept.used.elapsed() < KEPT_FOR);
        if let Some(at) = self.kept.iter().position(|kept| kept.text == text) {
            let mut kept = self.kept.remove(at);
            if !cancel.is_cancelled(sentence) {
                out(Speech::Timing {
                    words: kept.words.clone(),
                    length_ms: kept.length_ms,
                });
            }
            if !cancel.is_cancelled(sentence) {
                out(Speech::Sound(kept.sound.clone()));
            }
            kept.used = Instant::now();
            self.keep(kept);
            return Ok(());
        }
        if !short(text) {
            return self.inner.say(sentence, text, cancel, out);
        }
        let mut made = Kept {
            text: text.to_owned(),
            words: Vec::new(),
            length_ms: 0,
            sound: Vec::new(),
            used: Instant::now(),
        };
        self.inner.say(sentence, text, cancel, &mut |part| {
            match &part {
                Speech::Timing { words, length_ms } | Speech::Retimed { words, length_ms } => {
                    made.words.clone_from(words);
                    made.length_ms = *length_ms;
                }
                Speech::Sound(sound) => made.sound.extend_from_slice(sound),
            }
            out(part);
        })?;
        // One that was stopped half way is not the whole sentence.
        if !cancel.is_cancelled(sentence) && !made.sound.is_empty() {
            self.keep(made);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Counts how often it is really asked.
    struct Counting(Arc<AtomicUsize>);

    impl Speaker for Counting {
        fn rate(&self) -> u32 {
            24_000
        }

        fn say(
            &mut self,
            _: u64,
            text: &str,
            _: &Cancel,
            out: &mut dyn FnMut(Speech),
        ) -> Result<(), VoiceError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            out(Speech::Timing {
                words: Vec::new(),
                length_ms: 10,
            });
            out(Speech::Sound(vec![1; text.len()]));
            Ok(())
        }
    }

    #[test]
    fn a_short_sentence_is_made_once_and_a_long_one_every_time() {
        let asked = Arc::new(AtomicUsize::new(0));
        let mut voice = Remembering::new(Box::new(Counting(Arc::clone(&asked))));
        let mut say = |text: &str| {
            let mut parts = 0_usize;
            let made = voice.say(1, text, &Cancel::default(), &mut |_| {
                parts = parts.saturating_add(1);
            });
            assert!(made.is_ok());
            assert_eq!(parts, 2);
        };
        say("Sure, look.");
        say("Sure, look.");
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        say("This one has far too many words.");
        say("This one has far too many words.");
        assert_eq!(asked.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_stopped_sentence_is_not_kept() {
        let asked = Arc::new(AtomicUsize::new(0));
        let mut voice = Remembering::new(Box::new(Counting(Arc::clone(&asked))));
        let cancel = Cancel::default();
        let made = voice.say(1, "Sure.", &cancel, &mut |_| cancel.through(1));
        assert!(made.is_ok());
        assert!(voice.say(2, "Sure.", &cancel, &mut |_| {}).is_ok());
        assert_eq!(asked.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn only_so_many_are_kept() {
        let mut voice = Remembering::new(Box::new(Counting(Arc::default())));
        for n in 0..60 {
            assert!(
                voice
                    .say(1, &format!("No {n}."), &Cancel::default(), &mut |_| {})
                    .is_ok()
            );
        }
        assert_eq!(voice.kept.len(), MOST_KEPT);
    }
}
