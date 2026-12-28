//! Choosing the next speech token from the model's scores, as the model's own example does it:
//! tokens said before count for less, then temperature, the likeliest thousand, and of those the
//! smallest set that holds 95 in 100 of the chance.

/// Temperature, the share of the chance kept, how many of the likeliest are looked at, and how
/// much a token said before is held against it.
const TEMPERATURE: f32 = 0.8;
const TOP_P: f32 = 0.95;
const TOP_K: usize = 1_000;
const REPETITION: f32 = 1.2;

/// `SplitMix64`: small, and the same for the same seed on every computer.
#[derive(Debug)]
pub(super) struct Random(u64);

impl Random {
    pub(super) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A number in `0.0..1.0`.
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let top = u16::try_from((mixed ^ (mixed >> 31)) >> 48).unwrap_or(u16::MAX);
        f32::from(top) / 65_536.0
    }
}

/// The next token, given the scores and which tokens have been said.
pub(super) fn next(scores: &[f32], said: &[bool], random: &mut Random) -> usize {
    let mut ranked: Vec<(f32, usize)> = scores
        .iter()
        .enumerate()
        .map(|(token, &score)| {
            let heard = said.get(token).copied().unwrap_or(false);
            let score = match (heard, score < 0.0) {
                (true, true) => score * REPETITION,
                (true, false) => score / REPETITION,
                (false, _) => score,
            };
            (score / TEMPERATURE, token)
        })
        .collect();
    let keep = TOP_K.min(ranked.len());
    if keep < ranked.len() {
        ranked.select_nth_unstable_by(keep, |a, b| b.0.total_cmp(&a.0));
        ranked.truncate(keep);
    }
    ranked.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let best = ranked.first().map_or(0.0, |first| first.0);
    let chances: Vec<f32> = ranked
        .iter()
        .map(|(score, _)| (score - best).exp())
        .collect();
    let total: f32 = chances.iter().sum();
    // Everything whose chance starts below the share kept, the likeliest always.
    let mut reached = 0.0;
    let within: Vec<f32> = chances
        .iter()
        .take_while(|&&chance| {
            let starts = reached / total;
            reached += chance;
            starts < TOP_P
        })
        .copied()
        .collect();
    let mut left = random.unit() * within.iter().sum::<f32>();
    for (chance, (_, token)) in within.iter().zip(&ranked) {
        left -= chance;
        if left <= 0.0 {
            return *token;
        }
    }
    ranked.first().map_or(0, |first| first.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_chooses_the_same_and_the_hopeless_are_never_chosen() {
        let scores = [5.0, 4.5, -20.0, 4.0, -30.0];
        let pick = |seed| {
            let mut random = Random::new(seed);
            (0..50)
                .map(|_| next(&scores, &[], &mut random))
                .collect::<Vec<_>>()
        };
        assert_eq!(pick(7), pick(7));
        assert!(pick(7).iter().all(|token| [0, 1, 3].contains(token)));
        assert!(pick(7).contains(&1), "not only the likeliest");
    }

    #[test]
    fn a_token_said_before_counts_for_less() {
        let scores = [5.0, 5.0];
        let said = [true, false];
        let mut random = Random::new(1);
        let second = (0..200)
            .filter(|_| next(&scores, &said, &mut random) == 1)
            .count();
        assert!(second > 120, "{second}");
    }
}
