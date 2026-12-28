//! Which of several ways of setting a diagram out looks best: how large it can be shown on a
//! screen, then how few arrows cross or run through words, then how short the arrows are.

use crate::scene::{Rect, crossings, length, path_of};

use super::{Piece, sketch};

/// The screen a whole diagram should fit, about 16 to 10.
const SCREEN: (f64, f64) = (1440.0, 900.0);

#[derive(Debug, Clone, Copy)]
pub(super) struct Score {
    /// How large it is shown when all of it has to fit the screen.
    zoom: f64,
    /// Words of arrows that lie on a part, which nobody can read.
    buried: usize,
    /// Arrows that cross, and words that an arrow runs through, which is worse.
    tangles: usize,
    /// The length of all the arrows.
    arrows: f64,
}

pub(super) fn of<'a>(pieces: impl Iterator<Item = &'a Piece>) -> Score {
    let pieces: Vec<Piece> = pieces.cloned().collect();
    let all = pieces
        .iter()
        .map(Piece::extent)
        .reduce(Rect::union)
        .unwrap_or_default();
    let ways: Vec<_> = pieces
        .iter()
        .filter(|p| p.ends.is_some())
        .map(|p| (p, path_of(&p.mark)))
        .collect();
    // What words must not lie on: the parts, though an area's empty room will do.
    let parts: Vec<Rect> = pieces
        .iter()
        .filter(|p| p.ends.is_none() && !p.framing && !p.mark.titled)
        .map(Piece::rect)
        .collect();
    let words = ways
        .iter()
        .enumerate()
        .filter(|(_, (piece, _))| !piece.mark.label.is_empty())
        .map(|(i, (piece, way))| (i, super::nodes::words_at(way, &piece.mark.label)));
    let buried = words
        .clone()
        .filter(|(_, words)| parts.iter().any(|part| part.shared(*words) > 60.0))
        .count();
    let struck = words
        .filter(|(i, words)| {
            ways.iter()
                .enumerate()
                .any(|(j, (_, other))| *i != j && words.crossed(other))
        })
        .count();
    let crossed = crossings(&sketch(&pieces).things(), &[]).len();
    Score {
        zoom: (SCREEN.0 / all.width.max(1.0))
            .min(SCREEN.1 / all.height.max(1.0))
            .min(1.0),
        buried,
        tangles: crossed.saturating_add(struck.saturating_mul(2)),
        arrows: ways.iter().map(|(_, way)| length(way)).sum(),
    }
}

/// The place of the best of them. Each says whether it is folded; folding has to make it
/// clearly larger to count. Of those shown nearly as large as the largest, or large enough to
/// read, the one with the fewest tangles wins. Buried words rule a way out if any way has none.
pub(super) fn best(of: &[(bool, Score)]) -> usize {
    let least = of.iter().map(|(_, s)| s.buried).min().unwrap_or(0);
    let largest = |folded: bool| {
        of.iter()
            .filter(|(f, s)| *f == folded && s.buried == least)
            .map(|(_, s)| s.zoom)
            .fold(0.0, f64::max)
    };
    let open = largest(false);
    let worth: Vec<(usize, Score)> = of
        .iter()
        .enumerate()
        .filter(|(_, (folded, s))| s.buried == least && (!folded || s.zoom >= open * 1.15))
        .map(|(i, (_, s))| (i, *s))
        .collect();
    let top = worth.iter().map(|(_, s)| s.zoom).fold(0.0, f64::max);
    let enough = (top * 0.9).min(0.65);
    worth
        .iter()
        .filter(|(_, s)| s.zoom >= enough)
        .min_by(|(_, a), (_, b)| {
            a.tangles
                .cmp(&b.tangles)
                .then(a.arrows.total_cmp(&b.arrows))
        })
        .map_or(0, |(i, _)| *i)
}
