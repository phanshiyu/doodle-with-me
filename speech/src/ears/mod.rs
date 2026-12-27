//! Hears that somebody started or stopped talking. Each model is an adapter behind [`Ear`].

#[cfg(test)]
pub(crate) mod fake;
mod silero;
mod turns;

/// A change in whether somebody is talking. Times count the sound received.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Talking {
        at_ms: u64,
    },
    /// `at_ms` is where the speech ended.
    Quiet {
        at_ms: u64,
    },
}

/// The state of one microphone stream.
pub(crate) trait Ear: Send {
    /// Reads any amount of 16 kHz sound, the rate the protocol carries.
    fn hear(&mut self, samples: &[i16]) -> Vec<Change>;
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum EarsError {
    #[error("there is no voice detection adapter called {0}")]
    UnknownAdapter(String),
}

pub(crate) fn load(adapter: &str) -> Result<Box<dyn Ear>, EarsError> {
    match adapter {
        "silero" => Ok(Box::new(silero::SileroEar::new())),
        other => Err(EarsError::UnknownAdapter(other.to_owned())),
    }
}

/// What every adapter has to do.
#[cfg(test)]
pub(crate) mod suite {
    use super::{Change, Ear};

    /// `make` gives a fresh adapter. `speech` is 16 kHz sound of somebody talking, with no
    /// silence in front of it.
    pub(crate) fn check(make: &dyn Fn() -> Box<dyn Ear>, speech: &[i16]) {
        assert_eq!(make().hear(&vec![0; 32_000]), [], "silence is not talking");
        let mut sound = vec![0; 16_000];
        sound.extend_from_slice(speech);
        sound.resize(sound.len().saturating_add(16_000), 0);
        let whole = make().hear(&sound);
        assert!(
            matches!(
                whole.first(),
                Some(Change::Talking { at_ms }) if (900..=1_150).contains(at_ms)
            ),
            "talking is noticed within 150 ms: {whole:?}"
        );
        assert!(
            matches!(whole.last(), Some(Change::Quiet { .. })),
            "quiet follows: {whole:?}"
        );
        let mut ear = make();
        let pieces: Vec<Change> = sound.chunks(321).flat_map(|p| ear.hear(p)).collect();
        assert_eq!(pieces, whole, "the size of the pieces does not matter");
    }
}
