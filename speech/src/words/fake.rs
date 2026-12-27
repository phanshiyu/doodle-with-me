//! An adapter for tests: loud sound says "box".

use super::{Heard, Recogniser, WordsError};

#[derive(Debug)]
pub(crate) struct FakeRecogniser;

impl Recogniser for FakeRecogniser {
    fn transcribe(&mut self, samples: &[i16]) -> Result<Heard, WordsError> {
        let loud = samples.iter().any(|s| s.unsigned_abs() > 1_000);
        Ok(Heard {
            text: if loud {
                "box".to_owned()
            } else {
                String::new()
            },
            sure: loud,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fake_passes_the_suite() {
        super::super::suite::check(&mut FakeRecogniser, &vec![5_000; 16_000], "box");
    }
}
