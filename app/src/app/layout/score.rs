//! Which of several ways of setting a diagram out looks best: how large it can be shown on a
//! screen, then how few arrows cross or run through words, then how short the arrows are.

use crate::scene::{Rect, crossings, length, path_of};

use super::geometry::{FONT, room};
use super::nodes::lines_of;
use super::{Piece, is_area, sketch};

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

/// The smallest the words of a diagram are on screen before the page stops zooming out to show
/// it, in pixels.
const READABLE: f64 = 12.0;

/// How large something this size is shown when all of it has to fit the screen.
fn zoom_of(all: Rect) -> f64 {
    (SCREEN.0 / all.width.max(1.0))
        .min(SCREEN.1 / all.height.max(1.0))
        .min(1.0)
}

/// How much larger a folded layout has to be shown to count.
const FOLD_GAIN: f64 = 1.15;

/// How much smaller a clearer layout may be shown, and one with at most half the tangles.
const LEAST_ZOOM: f64 = 0.7;
const LEAST_ZOOM_HALVED: f64 = 0.6;

impl Score {
    /// Whether a folded layout with its parts in this much room could count as better than
    /// this one. Its arrows only take more.
    pub(super) fn could_gain(&self, parts: Rect) -> bool {
        zoom_of(parts) >= self.zoom * FOLD_GAIN
    }

    /// Whether this layout is easier to follow than `other`: no more words that can't be read,
    /// fewer tangles, or as few with shorter arrows, and not shown much smaller.
    pub(super) fn clearer_than(&self, other: &Self) -> bool {
        let halved = self.tangles.saturating_mul(2) <= other.tangles && other.tangles > 2;
        let least = if halved {
            LEAST_ZOOM_HALVED
        } else {
            LEAST_ZOOM
        };
        self.buried <= other.buried
            && self.zoom >= other.zoom * least
            && (self.tangles < other.tangles
                || (self.tangles == other.tangles && self.arrows < other.arrows))
    }

    /// Whether all of it can be shown on the screen with its words large enough to read.
    pub(super) fn readable(&self) -> bool {
        self.zoom >= READABLE / f64::from(FONT)
    }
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
    let edges: Vec<Rect> = pieces
        .iter()
        .filter(|p| is_area(&p.key))
        .flat_map(|p| lines_of(p.rect(), room(&p.mark.label, FONT).0))
        .collect();
    let struck = words
        .filter(|(i, words)| {
            edges.iter().any(|edge| edge.shared(*words) > 0.0)
                || ways
                    .iter()
                    .enumerate()
                    .any(|(j, (_, other))| *i != j && words.crossed(other))
        })
        .count();
    let crossed = crossings(&sketch(&pieces).things(), &[]).len();
    Score {
        zoom: zoom_of(all),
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
        .filter(|(_, (folded, s))| s.buried == least && (!folded || s.zoom >= open * FOLD_GAIN))
        .map(|(i, (_, s))| (i, *s))
        .collect();
    let top = worth.iter().map(|(_, s)| s.zoom).fold(0.0, f64::max);
    let cleanest = |enough: f64| {
        worth
            .iter()
            .filter(|(_, s)| s.zoom >= enough)
            .min_by(|(_, a), (_, b)| {
                a.tangles
                    .cmp(&b.tangles)
                    .then(a.arrows.total_cmp(&b.arrows))
            })
    };
    // From here up the words are read without zooming in: the page shows 60%, as it keeps a
    // margin and rounds down.
    let large = cleanest(top.min(0.635));
    // A little smaller is worth it for two arrows or more that no longer cross.
    let smaller = cleanest(top.min(0.6));
    match (large, smaller) {
        (Some((i, a)), Some((j, b))) => {
            if b.tangles.saturating_add(2) <= a.tangles {
                *j
            } else {
                *i
            }
        }
        _ => 0,
    }
}
