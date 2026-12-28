//! Where a new thing goes, given what is already there. Pure: sizes and fixed places in, a place
//! out. This is the relative layout, where the agent says "below the API"; others can sit beside
//! it.

use crate::app::layout::SHAPE_GAP;
use crate::domain::page::Kind;
use crate::domain::talk::Side;
use crate::scene::{Point, Rect};

/// Where the first thing goes: in view when the board opens.
pub(super) const FIRST: Point = (300.0, 260.0);
/// Between a thing and the next in its row, and in its column.
pub(super) const GAP_X: f64 = 100.0;
pub(super) const GAP_Y: f64 = 90.0;
/// The least that stays free around a thing: as much as between the parts of a plan.
const CLEAR: f64 = SHAPE_GAP;
/// A row of things placed one after another is this wide at most.
const ROW: f64 = 1_100.0;
/// How far the search for a free place goes.
const STEPS: u32 = 60;
/// Side by side first, then one lane over, and so on.
const LANES: [f64; 7] = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0];
/// Inside a container: the room kept at its edges, at its top for its words, and between things.
pub(super) const EDGE: f64 = 24.0;
pub(super) const TITLE: f64 = 56.0;
pub(super) const BETWEEN: f64 = 40.0;

/// Room a letter takes at the size the page writes words in shapes, and in loose text.
const LETTER: f64 = 16.0;
const SMALL_LETTER: f64 = 13.0;

fn letters(label: &str) -> f64 {
    f64::from(u16::try_from(label.chars().count()).unwrap_or(u16::MAX))
}

/// How large a shape has to be for its words to fit.
pub(super) fn size(kind: Kind, label: &str) -> (f64, f64) {
    let words = letters(label) * LETTER;
    // Widths go in steps, so that things of much the same words line up.
    let step = |width: f64| (width / 20.0).ceil() * 20.0;
    match kind {
        // An ellipse has room for words in its middle two thirds, a diamond in its middle half.
        Kind::Circle => (step(words.mul_add(1.42, 40.0)).clamp(140.0, 720.0), 110.0),
        Kind::Diamond => (step(words.mul_add(2.0, 40.0)).clamp(180.0, 900.0), 130.0),
        Kind::Text => (letters(label).mul_add(SMALL_LETTER, 8.0), 32.0),
        _ => (step(words + 40.0).clamp(180.0, 700.0), 90.0),
    }
}

/// What is already on the board and stays where it is.
#[derive(Debug, Default)]
pub(super) struct World {
    pub(super) solid: Vec<Rect>,
    pub(super) lines: Vec<Vec<Point>>,
    /// Where nothing loose goes: each diagram with an empty cell all round it.
    pub(super) kept_off: Vec<Rect>,
}

impl World {
    pub(super) fn free(&self, spot: Rect) -> bool {
        !self.solid.iter().any(|other| spot.touches(*other, CLEAR))
            && !self.lines.iter().any(|line| spot.grown(6.0).crossed(line))
            && !self.kept_off.iter().any(|room| room.shared(spot) > 0.0)
    }
}

/// The first free place on that side of `anchor`: straight across first, then a lane over, then
/// further out. So rows and columns line up.
pub(super) fn beside(
    (width, height): (f64, f64),
    side: Side,
    anchor: Rect,
    gap: f64,
    world: &World,
) -> Rect {
    let (cx, cy) = anchor.centre();
    let middle = (cx - width / 2.0, cy - height / 2.0);
    let across = matches!(side, Side::RightOf | Side::LeftOf);
    let lane = if across {
        height + BETWEEN
    } else {
        width + BETWEEN
    };
    let step = if across { width + gap } else { height + GAP_Y };
    let at = |out: f64, over: f64| {
        let (x, y) = match side {
            Side::LeftOf => (anchor.x - gap - width - out, middle.1 + over),
            Side::Above => (middle.0 + over, anchor.y - gap - height - out),
            Side::Below => (middle.0 + over, anchor.bottom() + gap + out),
            _ => (anchor.right() + gap + out, middle.1 + over),
        };
        Rect::new(x.round(), y.round(), width, height)
    };
    for n in 0..STEPS {
        for over in LANES {
            let spot = at(f64::from(n) * step, over * lane);
            if world.free(spot) {
                return spot;
            }
        }
    }
    below_all((width, height), world)
}

/// A place under everything, which is always free.
pub(super) fn below_all((width, height): (f64, f64), world: &World) -> Rect {
    let lines = world.lines.iter().filter_map(|line| Rect::around(line));
    let taken = world.solid.iter().chain(&world.kept_off).copied();
    let all = taken.chain(lines).reduce(Rect::union);
    let (x, y) = all.map_or(FIRST, |all| (all.x, all.bottom() + GAP_Y));
    Rect::new(x.round(), y.round(), width, height)
}

/// Where a thing goes when nothing says: after the last one, or on a new row when this one is
/// long enough.
pub(super) fn after(size: (f64, f64), last: Option<Rect>, world: &World) -> Rect {
    let Some(last) = last else {
        let first = Rect::new(FIRST.0, FIRST.1, size.0, size.1);
        return if world.free(first) {
            first
        } else {
            beside(size, Side::RightOf, first, GAP_X, world)
        };
    };
    let left = world.solid.iter().map(|r| r.x).fold(last.x, f64::min);
    if last.right() + GAP_X + size.0 > left + ROW {
        let under = below_all(size, world);
        return Rect::new(left, under.y, size.0, size.1);
    }
    beside(size, Side::RightOf, last, GAP_X, world)
}

/// The first free place inside `container`, row by row.
pub(super) fn inside((width, height): (f64, f64), container: Rect, world: &World) -> Option<Rect> {
    let from = |start: f64, step: f64, last: f64| {
        std::iter::successors(Some(start), move |at| Some(at + step))
            .take_while(move |at| *at <= last)
    };
    let free = |spot: &Rect| !world.solid.iter().any(|o| spot.touches(*o, BETWEEN - 1.0));
    from(
        container.y + TITLE,
        10.0,
        container.bottom() - EDGE - height + 1.0,
    )
    .flat_map(|y| {
        from(
            container.x + EDGE,
            20.0,
            container.right() - EDGE - width + 1.0,
        )
        .map(move |x| Rect::new(x.round(), y.round(), width, height))
    })
    .find(free)
}

/// The room a ring around `held` takes: an ellipse that goes round the corners too.
pub(super) fn ring(held: Rect) -> Rect {
    let (cx, cy) = held.centre();
    let (width, height) = (
        held.width.mul_add(1.3, 24.0),
        held.height.mul_add(1.3, 36.0),
    );
    Rect::new(
        (cx - width / 2.0).round(),
        (cy - height / 2.0).round(),
        width.round(),
        height.round(),
    )
}
