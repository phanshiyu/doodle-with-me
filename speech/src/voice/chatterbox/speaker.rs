//! The voice itself: what Chatterbox's speech encoder made of six seconds of our own Kokoro
//! Heart, by `scripts/make-voice`. It is part of the program, so the encoder is not needed and no
//! other voice can be put in its place.

const HEART: &[u8] = include_bytes!("heart.voice");

/// The width of a conditioning step and of a speaker's feature frame, and the length of a
/// speaker's embedding.
pub(super) const CONDITION_WIDTH: usize = 1_024;
pub(super) const FEATURE_WIDTH: usize = 80;
pub(super) const EMBEDDING: usize = 192;

#[derive(Debug)]
pub(super) struct Voice {
    /// What goes before the words, for the language model.
    pub(super) condition: Vec<f32>,
    /// The voice's own speech tokens, which the decoder is given before the new ones.
    pub(super) prompt: Vec<i64>,
    pub(super) embedding: Vec<f32>,
    pub(super) features: Vec<f32>,
}

impl Voice {
    pub(super) fn heart() -> Option<Self> {
        Self::read(HEART)
    }

    fn read(file: &[u8]) -> Option<Self> {
        let mut rest = file.strip_prefix(b"DWMV1")?;
        let mut take = |count: usize| {
            let (taken, after) = rest.split_at_checked(count)?;
            rest = after;
            Some(taken)
        };
        let mut size = || {
            let bytes: [u8; 4] = take(4)?.try_into().ok()?;
            usize::try_from(u32::from_le_bytes(bytes)).ok()
        };
        let (steps, tokens, frames) = (size()?, size()?, size()?);
        let mut floats = |count: usize| {
            let (chunks, _) = take(count.checked_mul(4)?)?.as_chunks::<4>();
            Some(
                chunks
                    .iter()
                    .map(|b| f32::from_le_bytes(*b))
                    .collect::<Vec<_>>(),
            )
        };
        let condition = floats(steps.checked_mul(CONDITION_WIDTH)?)?;
        let (chunks, _) = take(tokens.checked_mul(8)?)?.as_chunks::<8>();
        let prompt = chunks.iter().map(|b| i64::from_le_bytes(*b)).collect();
        let mut floats = |count: usize| {
            let (chunks, _) = take(count.checked_mul(4)?)?.as_chunks::<4>();
            Some(
                chunks
                    .iter()
                    .map(|b| f32::from_le_bytes(*b))
                    .collect::<Vec<_>>(),
            )
        };
        let embedding = floats(EMBEDDING)?;
        let features = floats(frames.checked_mul(FEATURE_WIDTH)?)?;
        rest.is_empty().then_some(Self {
            condition,
            prompt,
            embedding,
            features,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_voice_reads_whole() {
        let voice = Voice::heart();
        assert!(voice.is_some());
        let Some(voice) = voice else { return };
        assert_eq!(voice.condition.len() % CONDITION_WIDTH, 0);
        assert_eq!(voice.features.len() % FEATURE_WIDTH, 0);
        // The model loses its place with fewer conditioning steps than it was trained with.
        assert_eq!(voice.condition.len() / CONDITION_WIDTH, 151);
        assert!(
            voice.prompt.len() >= 70,
            "about three seconds for the decoder"
        );
        assert!(Voice::read(b"DWMV1\x01").is_none());
    }
}
