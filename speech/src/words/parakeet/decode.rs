//! Greedy decoding of a transducer: at each frame of sound, ask what comes after the tokens so
//! far, until the answer is "nothing here".
//!
//! Two kinds, told apart by the size of the joiner's answer. An RNN-T answers with one score per
//! token and moves one frame at a time. A TDT adds scores for how many frames to move, 0 to 4.
//! Both are written as sherpa-onnx decodes them.

use super::super::WordsError;
use super::super::text::{best_of, probability_of};

/// The most tokens read from one frame, so a model that never says "nothing" can't go on forever.
const MOST_PER_FRAME: u32 = 10;

/// The two parts of the model that decoding asks.
pub(super) trait Network {
    /// What the prediction network said after the tokens so far, and its memory.
    type Step;
    /// Takes in one more token. The first call is given the blank and nothing before it.
    fn predict(
        &mut self,
        token: usize,
        after: Option<&Self::Step>,
    ) -> Result<Self::Step, WordsError>;
    /// The joiner's scores for one frame.
    fn join(&mut self, frame: usize, step: &Self::Step) -> Result<Vec<f32>, WordsError>;
}

/// The tokens read from `frames` frames, each with the probability it was given. `tokens` is the
/// size of the token table, whose last entry is the blank.
pub(super) fn greedy<N: Network>(
    network: &mut N,
    frames: usize,
    tokens: usize,
) -> Result<Vec<(usize, f32)>, WordsError> {
    let blank = tokens.checked_sub(1).ok_or(WordsError::Run)?;
    let mut step = network.predict(blank, None)?;
    let mut read = Vec::new();
    let mut frame = 0_usize;
    let mut here = 0_u32;
    while frame < frames {
        let scores = network.join(frame, &step)?;
        let (words, moves) = scores.split_at_checked(tokens).ok_or(WordsError::Run)?;
        let best = best_of(words);
        let mut skip = if moves.is_empty() {
            usize::from(best == blank)
        } else {
            best_of(moves)
        };
        if best != blank {
            read.push((best, probability_of(words, best)));
            step = network.predict(best, Some(&step))?;
            here = here.saturating_add(1);
        }
        if skip == 0 && (best == blank || here >= MOST_PER_FRAME) {
            skip = 1;
        }
        if skip > 0 {
            here = 0;
        }
        frame = frame.saturating_add(skip);
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers from a script: what to say at each frame, after how many tokens.
    struct Script {
        /// `(frame, tokens so far, best token, move)`; anything else is blank.
        says: Vec<(usize, usize, usize, Option<usize>)>,
        asked: Vec<usize>,
    }

    const BLANK: usize = 3;

    impl Network for Script {
        type Step = usize;

        fn predict(&mut self, token: usize, after: Option<&usize>) -> Result<usize, WordsError> {
            // The first call, and only that one, is given the blank.
            if after.is_none() != (token == BLANK) {
                return Err(WordsError::Run);
            }
            Ok(after.map_or(0, |count| count.saturating_add(1)))
        }

        fn join(&mut self, frame: usize, step: &usize) -> Result<Vec<f32>, WordsError> {
            self.asked.push(frame);
            let timed = self.says.iter().any(|says| says.3.is_some());
            let found = self
                .says
                .iter()
                .find(|says| says.0 == frame && says.1 == *step);
            let (best, moves) = found.map_or((BLANK, Some(1)), |says| (says.2, says.3));
            let one_hot = |at: usize, size: usize| {
                (0..size).map(move |n| f32::from(u8::from(n == at)) * 20.0)
            };
            let mut scores: Vec<f32> = one_hot(best, 4).collect();
            if timed {
                scores.extend(one_hot(moves.unwrap_or(0), 5));
            }
            Ok(scores)
        }
    }

    fn read(says: Vec<(usize, usize, usize, Option<usize>)>) -> (Vec<usize>, Vec<usize>) {
        let mut script = Script {
            says,
            asked: Vec::new(),
        };
        let tokens = greedy(&mut script, 6, 4).unwrap_or_default();
        (
            tokens.into_iter().map(|(token, _)| token).collect(),
            script.asked,
        )
    }

    #[test]
    fn an_rnnt_stays_on_a_frame_until_it_says_blank() {
        let (tokens, asked) = read(vec![(1, 0, 0, None), (1, 1, 2, None), (4, 2, 1, None)]);
        assert_eq!(tokens, [0, 2, 1]);
        assert_eq!(asked, [0, 1, 1, 1, 2, 3, 4, 4, 5]);
    }

    #[test]
    fn a_tdt_moves_as_far_as_it_says() {
        let (tokens, asked) = read(vec![
            (0, 0, 1, Some(3)),
            (3, 1, 2, Some(0)),
            (3, 2, 0, Some(2)),
        ]);
        assert_eq!(tokens, [1, 2, 0]);
        assert_eq!(asked, [0, 3, 3, 5]);
    }

    #[test]
    fn a_blank_that_does_not_move_moves_one() {
        let (tokens, asked) = read(vec![(0, 0, BLANK, Some(0))]);
        assert_eq!(tokens, Vec::<usize>::new());
        assert_eq!(asked, [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_frame_is_left_after_ten_tokens() {
        let forever = (0..30).map(|count| (0, count, 1, None)).collect();
        assert_eq!(read(forever).0.len(), 10);
    }
}
