//! The reasons the agent wrote for two things that lie on each other on purpose. A reason belongs
//! to the pair and to how both looked when it was written: once either is moved, resized or
//! redrawn, it no longer counts.

use super::{Point, Rect, Scene, Thing};

/// The most reasons kept.
const MOST_ALLOWED: usize = 200;
/// Less than this is no move.
const STILL: f64 = 0.5;

/// How a thing looked when a reason was given for it.
#[derive(Debug, Clone, PartialEq)]
struct Look {
    rect: Rect,
    path: Vec<Point>,
    text: Option<String>,
}

impl Look {
    fn of(thing: &Thing) -> Self {
        Self {
            rect: thing.rect,
            path: thing.path.clone(),
            text: thing.text.clone(),
        }
    }

    fn is(&self, thing: &Thing) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= STILL;
        let (a, b) = (self.rect, thing.rect);
        near(a.x, b.x)
            && near(a.y, b.y)
            && near(a.width, b.width)
            && near(a.height, b.height)
            && self.text == thing.text
            && self.path.len() == thing.path.len()
            && self
                .path
                .iter()
                .zip(&thing.path)
                .all(|(p, q)| near(p.0, q.0) && near(p.1, q.1))
    }
}

/// A reason for one pair of things.
#[derive(Debug, Clone)]
pub(crate) struct Allowed {
    /// The two things, by id, in order.
    ids: [String; 2],
    looks: [Look; 2],
    pub(crate) why: String,
}

fn ordered<'a>(a: &'a Thing, b: &'a Thing) -> [&'a Thing; 2] {
    if a.id <= b.id { [a, b] } else { [b, a] }
}

impl Scene {
    /// Keeps a reason for a pair, in place of any it had.
    pub(crate) fn allow(&mut self, a: &Thing, b: &Thing, why: &str) {
        let [first, second] = ordered(a, b);
        self.allowed
            .retain(|kept| kept.ids != [first.id.clone(), second.id.clone()]);
        if self.allowed.len() >= MOST_ALLOWED {
            self.allowed.remove(0);
        }
        self.allowed.push(Allowed {
            ids: [first.id.clone(), second.id.clone()],
            looks: [Look::of(first), Look::of(second)],
            why: why.trim().to_owned(),
        });
    }

    /// The reason that still holds for this pair: both are as they were when it was written.
    pub(crate) fn allowed(&self, things: &[Thing], a: &str, b: &str) -> Option<&str> {
        let pair = if a <= b { [a, b] } else { [b, a] };
        let kept = self
            .allowed
            .iter()
            .find(|kept| kept.ids.iter().zip(pair).all(|(id, want)| id == want))?;
        let holds = kept.ids.iter().zip(&kept.looks).all(|(id, look)| {
            things
                .iter()
                .find(|thing| thing.id == *id)
                .is_some_and(|thing| look.is(thing))
        });
        holds.then_some(kept.why.as_str())
    }
}
