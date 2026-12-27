//! Turns "a box called Queue, right of API" into strokes with places and times.

use crate::domain::page::{Boxed, Kind, Stroke, Word};
use crate::domain::talk::Want;
use crate::scene::{Drawn, Rect, Scene};

/// Where the first box goes: in view when the board opens.
const FIRST: (i64, i64) = (300, 260);
const HEIGHT: i64 = 92;
const NARROWEST: i64 = 190;
const WIDEST: i64 = 460;
/// Room a letter of a label needs, and the room around them.
const LETTER: i64 = 16;
const PADDING: i64 = 48;
/// Between one box and the next.
const GAP: i64 = 80;
/// The least that stays free around a box.
const CLEAR: i64 = 30;
/// How long a box takes to draw.
const DRAWING_MS: u64 = 1_200;

/// A box with its place, waiting for the voice to say when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planned {
    pub(crate) shape: String,
    /// Which word of the sentence to start on.
    word: Option<usize>,
    on_word: Option<String>,
}

/// A word the way it is compared: letters and digits only.
fn bare(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// Where the word or words stand in the sentence.
fn find(words: &[String], wanted: &str) -> Option<usize> {
    let wanted: Vec<String> = wanted
        .split_whitespace()
        .map(bare)
        .filter(|w| !w.is_empty())
        .collect();
    if wanted.is_empty() {
        return None;
    }
    words
        .windows(wanted.len())
        .position(|window| window == wanted.as_slice())
}

fn width(label: &str) -> i64 {
    let letters = i64::try_from(label.chars().count()).unwrap_or(WIDEST);
    letters
        .saturating_mul(LETTER)
        .saturating_add(PADDING)
        .clamp(NARROWEST, WIDEST)
}

/// The first free spot at or right of `start`.
fn free(taken: &[Rect], mut start: Rect) -> Rect {
    // Each pass moves past at least one rectangle's right edge, so this ends.
    for _ in 0..=taken.len() {
        let Some(hit) = taken.iter().find(|other| start.touches(**other, CLEAR)) else {
            break;
        };
        start.x = hit.right().saturating_add(GAP);
    }
    start
}

/// Gives each wanted box a place on the board and puts it there. The notes say what could not be
/// done as asked.
pub(crate) fn place(
    scene: &mut Scene,
    sentence: u64,
    text: &str,
    wants: &[Want],
    mut next_shape: impl FnMut() -> String,
) -> (Vec<Planned>, Vec<String>) {
    let words: Vec<String> = text
        .split_whitespace()
        .map(bare)
        .filter(|w| !w.is_empty())
        .collect();
    let mut planned = Vec::new();
    let mut notes = Vec::new();
    for want in wants {
        let anchor = want.right_of.as_deref().and_then(|label| {
            let found = scene.labelled(label);
            if found.is_none() {
                notes.push(format!(
                    "there is nothing labelled \"{label}\" on the board, so \"{}\" went next to your last box",
                    want.label
                ));
            }
            found
        });
        let (x, y) = anchor
            .or_else(|| scene.last())
            .map_or(FIRST, |left| (left.right().saturating_add(GAP), left.y));
        let spot = free(
            &scene.taken(),
            Rect {
                x,
                y,
                width: width(&want.label),
                height: HEIGHT,
            },
        );
        let word = want.on_word.as_deref().and_then(|wanted| {
            let at = find(&words, wanted);
            if at.is_none() {
                notes.push(format!(
                    "\"{wanted}\" is not in the sentence, so \"{}\" is drawn from the start",
                    want.label
                ));
            }
            at
        });
        let shape = next_shape();
        scene.add(Drawn {
            boxed: Boxed {
                shape: shape.clone(),
                kind: Kind::Box,
                x: spot.x,
                y: spot.y,
                width: spot.width,
                height: spot.height,
                label: want.label.clone(),
                colour: want.colour,
            },
            sentence,
            done: false,
        });
        planned.push(Planned {
            shape,
            word,
            on_word: want.on_word.clone(),
        });
    }
    (planned, notes)
}

/// The start of the planned word in the voice's own word times.
fn start_of(planned: &Planned, words: &[Word]) -> u64 {
    let Some(at) = planned.word else { return 0 };
    let spoken: Vec<String> = words.iter().map(|word| bare(&word.text)).collect();
    // The voice may cut words differently from the text; then count.
    let at = planned
        .on_word
        .as_deref()
        .and_then(|wanted| find(&spoken, wanted))
        .unwrap_or(at);
    words.get(at).map_or(0, |word| word.start_ms)
}

/// The strokes of a sentence, now that the voice has said when each word comes. A box the person
/// has taken over in the meantime is left out.
pub(crate) fn strokes(scene: &Scene, planned: &[Planned], words: &[Word]) -> Vec<Stroke> {
    let shapes = scene.shapes();
    planned
        .iter()
        .filter_map(|plan| {
            let boxed = shapes.iter().find_map(|shape| match shape {
                crate::domain::page::Shape::Box(boxed) if boxed.shape == plan.shape => Some(boxed),
                _ => None,
            })?;
            let start_ms = start_of(plan, words);
            Some(Stroke {
                shape: boxed.shape.clone(),
                kind: boxed.kind,
                x: boxed.x,
                y: boxed.y,
                width: boxed.width,
                height: boxed.height,
                label: boxed.label.clone(),
                colour: boxed.colour,
                start_ms,
                end_ms: start_ms.saturating_add(DRAWING_MS),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
