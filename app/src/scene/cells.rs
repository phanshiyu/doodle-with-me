//! One grid over the whole board, so that a place can be said in two characters. Columns are
//! letters and rows are numbers. `A1` is where the first thing of a board goes. Left of column `A`
//! come `-A`, `-B` and so on, and above row 1 come `0`, `-1` and so on.

use super::{Rect, pixel};

/// A cell: an ordinary box with room for an arrow and its words beside it and under it.
pub(crate) const CELL: (f64, f64) = (280.0, 180.0);
/// The room a cell keeps free round what is in it.
pub(crate) const SPARE: (f64, f64) = (100.0, 90.0);
/// The top left corner of `A1`: an ordinary box at the start of a board sits in its middle.
const CORNER: (f64, f64) = (250.0, 215.0);
/// The furthest cell that can be named, each way.
const FURTHEST: i32 = 400;

/// A cell, counted from `A1` at zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cell {
    pub(crate) column: i32,
    pub(crate) row: i32,
}

/// A block of cells from one corner to the other, both in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cells {
    pub(crate) from: Cell,
    pub(crate) to: Cell,
}

fn letters(column: i32) -> String {
    let mut left = u32::try_from(column.saturating_abs()).unwrap_or(0);
    // Left of `A` is `-A`, which is one column before it.
    if column < 0 {
        left = left.saturating_sub(1);
    }
    let mut found = Vec::new();
    loop {
        let letter = u8::try_from(left.checked_rem(26).unwrap_or(0)).unwrap_or(0);
        found.push(char::from(b'A'.saturating_add(letter)));
        let Some(next) = left.checked_div(26).and_then(|n| n.checked_sub(1)) else {
            break;
        };
        left = next;
    }
    let sign = if column < 0 { "-" } else { "" };
    format!("{sign}{}", found.iter().rev().collect::<String>())
}

impl Cell {
    pub(crate) fn name(self) -> String {
        format!("{}{}", letters(self.column), self.row.saturating_add(1))
    }

    fn read(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_uppercase();
        let (left, text) = text
            .strip_prefix('-')
            .map_or((false, text.as_str()), |rest| (true, rest));
        let digits = text.find(|c: char| !c.is_ascii_uppercase())?;
        let (word, number) = text.split_at(digits);
        if word.is_empty() || word.len() > 2 {
            return None;
        }
        let at = word.bytes().fold(0_i32, |sum, b| {
            sum.saturating_mul(26)
                .saturating_add(i32::from(b.saturating_sub(b'A')).saturating_add(1))
        });
        let column = if left {
            at.saturating_neg()
        } else {
            at.saturating_sub(1)
        };
        let row = number.parse::<i32>().ok()?.checked_sub(1)?;
        (column.saturating_abs() <= FURTHEST && row.saturating_abs() <= FURTHEST)
            .then_some(Self { column, row })
    }

    /// The cell a point is in.
    pub(crate) fn of((x, y): (f64, f64)) -> Self {
        let index = |at: f64, from: f64, size: f64| {
            pixel(((at - from) / size).floor()).clamp(-FURTHEST, FURTHEST)
        };
        Self {
            column: index(x, CORNER.0, CELL.0),
            row: index(y, CORNER.1, CELL.1),
        }
    }

    pub(crate) fn rect(self) -> Rect {
        Rect::new(
            f64::from(self.column).mul_add(CELL.0, CORNER.0),
            f64::from(self.row).mul_add(CELL.1, CORNER.1),
            CELL.0,
            CELL.1,
        )
    }
}

impl Cells {
    /// `C2`, or `C2:E4`.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let (first, last) = text.split_once(':').unwrap_or((text, text));
        let (a, b) = (Cell::read(first)?, Cell::read(last)?);
        Some(Self {
            from: Cell {
                column: a.column.min(b.column),
                row: a.row.min(b.row),
            },
            to: Cell {
                column: a.column.max(b.column),
                row: a.row.max(b.row),
            },
        })
    }

    pub(crate) fn name(self) -> String {
        if self.from == self.to {
            self.from.name()
        } else {
            format!("{}:{}", self.from.name(), self.to.name())
        }
    }

    pub(crate) fn rect(self) -> Rect {
        self.from.rect().union(self.to.rect())
    }

    /// Where a thing of this size goes: in the middle of one cell, or filling several.
    pub(crate) fn spot(self, size: (f64, f64)) -> Rect {
        let room = self.rect();
        let (width, height) = if self.from == self.to {
            size
        } else {
            (room.width - SPARE.0, room.height - SPARE.1)
        };
        let (cx, cy) = room.centre();
        Rect::new(
            (cx - width / 2.0).round(),
            (cy - height / 2.0).round(),
            width,
            height,
        )
    }

    pub(crate) fn shifted(self, columns: i32, rows: i32) -> Self {
        let by = |cell: Cell| Cell {
            column: cell.column.saturating_add(columns),
            row: cell.row.saturating_add(rows),
        };
        Self {
            from: by(self.from),
            to: by(self.to),
        }
    }

    /// The blocks of the same shape round this one, the nearest first.
    pub(crate) fn near(self) -> impl Iterator<Item = Self> {
        let mut offsets: Vec<(i32, i32)> = (-6..=6_i32)
            .flat_map(|x| (-6..=6_i32).map(move |y| (x, y)))
            .collect();
        // Along the row before down it, and to the right before the left.
        offsets.sort_by_key(|&(x, y)| {
            (
                x.saturating_mul(x)
                    .saturating_add(y.saturating_mul(y).saturating_mul(2)),
                y.saturating_abs(),
                x.saturating_neg(),
                y.saturating_neg(),
            )
        });
        offsets.into_iter().map(move |(x, y)| self.shifted(x, y))
    }
}

/// The cells a thing covers, said as shortly as it can be: the one its middle is in, or for a
/// thing larger than a cell the block it spans.
pub(crate) fn cells_of(rect: Rect) -> Cells {
    if rect.width <= CELL.0 && rect.height <= CELL.1 {
        let cell = Cell::of(rect.centre());
        return Cells {
            from: cell,
            to: cell,
        };
    }
    Cells {
        from: Cell::of((rect.x + 2.0, rect.y + 2.0)),
        to: Cell::of((rect.right() - 2.0, rect.bottom() - 2.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<String> {
        Cells::read(text).map(Cells::name)
    }

    #[test]
    fn cells_and_blocks_are_read_and_named_the_same_way() {
        for name in ["A1", "C2", "Z9", "AA10", "-A1", "-B0", "A0", "B-1", "C2:E4"] {
            assert_eq!(read(name).as_deref(), Some(name));
        }
        assert_eq!(
            read("e4:c2").as_deref(),
            Some("C2:E4"),
            "either corner first"
        );
        for bad in ["", "C", "2", "C2:", "CCC1", "C9999", "c 2", "2C"] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn cells_before_the_first_are_left_of_and_above_it() {
        let at = |name: &str| Cells::read(name).map(Cells::rect).unwrap_or_default();
        assert!((at("-A1").right() - at("A1").x).abs() < 0.5);
        assert!((at("-B1").right() - at("-A1").x).abs() < 0.5);
        assert!((at("A0").bottom() - at("A1").y).abs() < 0.5);
        assert!((at("A-1").bottom() - at("A0").y).abs() < 0.5);
    }

    #[test]
    fn a_thing_sits_in_the_middle_of_its_cell_or_fills_its_block() {
        let one = Cells::read("B2").map(|c| (c.rect(), c.spot((180.0, 90.0))));
        assert!(
            one.is_some_and(|(cell, spot)| cell.centre() == spot.centre()
                && (spot.width, spot.height) == (180.0, 90.0))
        );
        let wide = Cells::read("C2:D2").map(|c| c.spot((180.0, 90.0)));
        assert!(wide.is_some_and(|s| (s.width, s.height) == (460.0, 90.0)));
        let tall = Cells::read("C2:C4").map(|c| c.spot((180.0, 90.0)));
        assert!(tall.is_some_and(|s| (s.width, s.height) == (180.0, 450.0)));
    }

    #[test]
    fn a_thing_knows_the_cell_it_is_in() {
        for name in ["A1", "C2", "-B0", "C2:E4"] {
            let cells = Cells::read(name);
            let found = cells.map(|c| cells_of(c.spot((180.0, 90.0))).name());
            assert_eq!(found.as_deref(), Some(name));
        }
    }
}
