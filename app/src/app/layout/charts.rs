//! Timelines, grids, two by twos and screens: each follows from the order it was written in.

use crate::domain::page::{Colour, Form, Head, Kind, Mark};
use crate::domain::talk::{BULLET, STRUCK};
use crate::scene::{Point, Rect};

use super::doc::{Device, Grid, List, Period, Quadrants, Screen, Timeline, Widget};
use super::geometry::{FONT, count, list_size, room, step, wrap};
use super::piece::{self, Names, Piece};

/// Periods to a row of a timeline.
const PERIODS: usize = 6;
/// The size of the lines under a title.
const SMALL: u16 = 16;

pub(super) fn timeline(timeline: &Timeline, origin: Point) -> Vec<Piece> {
    let mut names = Names::default();
    let events: Vec<Vec<String>> = timeline
        .periods
        .iter()
        .map(|p| p.events.iter().map(|e| wrap(e, 18)).collect())
        .collect();
    let widths: Vec<f64> = timeline
        .periods
        .iter()
        .zip(&events)
        .map(|(p, events)| {
            let wide = events
                .iter()
                .map(|e| room(e, SMALL).0)
                .fold(room(&p.label, FONT).0, f64::max);
            step((wide + 28.0).max(140.0))
        })
        .collect();
    let tall = events
        .iter()
        .map(|events| room(&events.join("\n"), SMALL).1)
        .fold(0.0, f64::max)
        + 62.0;
    let mut pieces = Vec::new();
    let mut y = origin.1;
    for (first, row) in (0_usize..)
        .step_by(PERIODS)
        .zip(timeline.periods.chunks(PERIODS))
    {
        let mut x = origin.0;
        let axis_y = y + 26.0;
        let top = y + 56.0;
        let mut row_width = 0.0;
        let mut sections: Vec<(usize, f64, f64)> = Vec::new();
        let mut made = Vec::new();
        for (n, period) in row.iter().enumerate() {
            let at = first.saturating_add(n);
            let width = widths.get(at).copied().unwrap_or(160.0);
            let words = events.get(at).map_or(&[][..], Vec::as_slice);
            let spot = Rect::new(x, top, width, tall);
            let mut piece = period_piece(period, words, spot, axis_y, &mut names);
            piece.brings = vec![format!("axis:{first}")];
            piece.holder = period.section.map(|s| format!("section:{s}:{first}"));
            made.push(piece);
            if let Some(section) = period.section {
                match sections.last_mut() {
                    Some(last) if last.0 == section => last.2 = x + width,
                    _ => sections.push((section, x, x + width)),
                }
            }
            x += width + 30.0;
            row_width = x - 30.0 - origin.0;
        }
        let mut axis = piece::path(
            Kind::Arrow,
            &[
                (origin.0 - 20.0, axis_y),
                (origin.0 + row_width + 40.0, axis_y),
            ],
            Colour::Plain,
        );
        axis.head = Some(Head::Arrow);
        let mut line = Piece::new(format!("axis:{first}"), "timeline".to_owned(), axis);
        line.framing = true;
        pieces.push(line);
        for (section, from, to) in sections {
            let title = timeline.sections.get(section).map_or("", String::as_str);
            let at = Rect::new(from - 10.0, y - 40.0, to - from + 20.0, tall + 106.0);
            pieces.push(section_frame(
                format!("section:{section}:{first}"),
                title,
                at,
                &mut names,
            ));
        }
        pieces.append(&mut made);
        y += tall + 160.0;
    }
    pieces
}

/// One period: its box with what happened under its name, and a dot on the line above it.
fn period_piece(
    period: &Period,
    events: &[String],
    at: Rect,
    axis_y: f64,
    names: &mut Names,
) -> Piece {
    let mut mark = piece::boxed(Kind::Box, at, &period.label, Colour::Blue);
    mark.titled = true;
    mark.rows = events
        .iter()
        .flat_map(|e| e.lines().map(str::to_owned))
        .collect();
    let centre = at.centre().0;
    let mut dot = piece::boxed(
        Kind::Circle,
        Rect::new(centre - 8.0, axis_y - 8.0, 16.0, 16.0),
        "",
        Colour::Blue,
    );
    dot.form = Some(Form::Start);
    mark.with.push(dot);
    mark.with.push(piece::path(
        Kind::Line,
        &[(centre, axis_y + 8.0), (centre, at.y)],
        Colour::Plain,
    ));
    Piece::new(
        format!("period:{}", period.label),
        names.take(&period.label),
        mark,
    )
}

/// The dashed frame round the periods of a section.
fn section_frame(key: String, title: &str, at: Rect, names: &mut Names) -> Piece {
    let mut mark = piece::boxed(Kind::Box, at, title, Colour::Plain);
    mark.titled = true;
    mark.dashed = true;
    let mut piece = Piece::new(key, names.take(title), mark);
    piece.framing = true;
    piece
}

/// Lists side by side, as equal columns.
pub(super) fn lists(lists: &[List], origin: Point) -> Vec<Piece> {
    let mut names = Names::default();
    let rows: Vec<Vec<String>> = lists
        .iter()
        .map(|list| list.lines.iter().map(|l| bulleted(l)).collect())
        .collect();
    let size = lists
        .iter()
        .zip(&rows)
        .map(|(list, rows)| list_size(&list.heading, rows))
        .fold((0.0, 0.0), |all: (f64, f64), own| {
            (all.0.max(own.0), all.1.max(own.1))
        });
    let mut x = origin.0;
    lists
        .iter()
        .zip(rows)
        .map(|(list, rows)| {
            let at = Rect::new(x, origin.1, size.0, size.1);
            x += size.0 + 30.0;
            let mut mark = piece::boxed(Kind::Box, at, &list.heading, Colour::Plain);
            mark.titled = true;
            mark.rows = rows;
            Piece::new(
                format!("list:{}", list.heading),
                names.take(&list.heading),
                mark,
            )
        })
        .collect()
}

/// A list's line as it stands in its box.
fn bulleted(line: &str) -> String {
    line.strip_prefix(STRUCK).map_or_else(
        || format!("{BULLET}{line}"),
        |words| format!("{STRUCK}{BULLET}{words}"),
    )
}

fn cell(at: Rect, words: &str, colour: Colour) -> Mark {
    let mut mark = piece::boxed(Kind::Box, at, words, colour);
    mark.form = Some(Form::Cell);
    mark
}

fn column_heads(
    grid: &Grid,
    (lefts, widths): (&[f64], &[f64]),
    (y, height): (f64, f64),
    names: &mut Names,
) -> Vec<Piece> {
    grid.columns
        .iter()
        .zip(lefts.iter().zip(widths))
        .map(|(head, (&x, &width))| {
            let colour = match head.to_lowercase().as_str() {
                "pros" | "good" => Colour::Green,
                "cons" | "bad" => Colour::Red,
                _ => Colour::Blue,
            };
            let mark = cell(Rect::new(x, y, width, height), &wrap(head, 18), colour);
            let mut piece = Piece::new(format!("column:{head}"), names.take(head), mark);
            piece.framing = true;
            piece
        })
        .collect()
}

pub(super) fn grid(grid: &Grid, origin: Point) -> Vec<Piece> {
    let mut names = Names::default();
    let columns = grid
        .rows
        .iter()
        .map(|r| r.cells.len())
        .max()
        .unwrap_or(0)
        .max(grid.columns.len());
    let headed = grid.rows.iter().any(|r| !r.head.is_empty());
    let wide = |words: &str| room(&wrap(words, 18), FONT).0 + 28.0;
    let widths: Vec<f64> = (0..columns)
        .map(|c| {
            let cells = grid
                .rows
                .iter()
                .filter_map(|r| r.cells.get(c))
                .map(|w| wide(w));
            let head = grid.columns.get(c).map_or(0.0, |w| wide(w));
            step(cells.fold(head, f64::max).max(140.0))
        })
        .collect();
    let first = if headed {
        step(
            grid.rows
                .iter()
                .map(|r| wide(&r.head))
                .fold(100.0, f64::max),
        )
    } else {
        0.0
    };
    let tall = |words: &str| (room(&wrap(words, 18), FONT).1 + 26.0).max(56.0);
    let mut pieces = Vec::new();
    let top = if grid.columns.is_empty() { 0.0 } else { 56.0 };
    let lefts: Vec<f64> = widths
        .iter()
        .scan(origin.0 + first, |x, w| {
            let here = *x;
            *x += w;
            Some(here)
        })
        .collect();
    if top > 0.0 {
        pieces = column_heads(grid, (&lefts, &widths), (origin.1, top), &mut names);
    }
    let mut y = origin.1 + top;
    for (r, row) in grid.rows.iter().enumerate() {
        let height = row
            .cells
            .iter()
            .map(|w| tall(w))
            .fold(tall(&row.head), f64::max);
        let mut head_key = None;
        if headed {
            let mark = cell(
                Rect::new(origin.0, y, first, height),
                &wrap(&row.head, 18),
                Colour::Blue,
            );
            let key = format!("row:{}:{r}", row.head);
            let mut piece = Piece::new(key.clone(), names.take(&row.head), mark);
            piece.framing = true;
            head_key = Some(key);
            pieces.push(piece);
        }
        for (c, words) in row.cells.iter().enumerate() {
            let (Some(&x), Some(&w)) = (lefts.get(c), widths.get(c)) else {
                continue;
            };
            if words.is_empty() {
                continue;
            }
            let mark = cell(Rect::new(x, y, w, height), &wrap(words, 18), Colour::Plain);
            let over = grid.columns.get(c);
            let wanted = match (over, row.head.is_empty()) {
                (Some(over), false) => format!("{} / {over}", row.head),
                _ => words.clone(),
            };
            let mut piece = Piece::new(format!("cell:{r}:{c}"), names.take(&wanted), mark);
            piece.aliases = vec![words.clone()];
            piece.brings = over
                .map(|h| format!("column:{h}"))
                .into_iter()
                .chain(head_key.clone())
                .collect();
            pieces.push(piece);
        }
        y += height;
    }
    pieces
}

/// The side of the square a two by two is drawn in.
const SQUARE: f64 = 620.0;

pub(super) fn quadrants(chart: &Quadrants, origin: Point) -> Vec<Piece> {
    let mut names = Names::default();
    let half = SQUARE / 2.0;
    let (left, top) = (origin.0 + 40.0, origin.1);
    let corners = [
        (half, 0.0, Colour::Green),
        (0.0, 0.0, Colour::Plain),
        (0.0, half, Colour::Plain),
        (half, half, Colour::Plain),
    ];
    let mut pieces = Vec::new();
    for ((n, name), (x, y, _)) in (1_u32..).zip(&chart.names).zip(corners) {
        let mut mark = cell(
            Rect::new(left + x, top + y, half, half),
            &wrap(name, 22),
            Colour::Plain,
        );
        mark.titled = true;
        mark.dashed = true;
        let wanted = if name.is_empty() {
            format!("quadrant {n}")
        } else {
            name.clone()
        };
        let mut piece = Piece::new(format!("quadrant:{n}"), names.take(&wanted), mark);
        piece.framing = true;
        pieces.push(piece);
    }
    let [low_x, high_x] = &chart.x;
    let [low_y, high_y] = &chart.y;
    let under = top + SQUARE + 12.0;
    let mut axes = piece::path(
        Kind::Arrow,
        &[(left - 12.0, under - 4.0), (left + SQUARE, under - 4.0)],
        Colour::Plain,
    );
    axes.head = Some(Head::Arrow);
    let mut up = piece::path(
        Kind::Arrow,
        &[(left - 12.0, under - 4.0), (left - 12.0, top)],
        Colour::Plain,
    );
    up.head = Some(Head::Arrow);
    axes.with.push(up);
    axes.with
        .push(piece::words(left, under + 4.0, low_x, SMALL));
    axes.with.push(piece::words(
        left + SQUARE - room(high_x, SMALL).0,
        under + 4.0,
        high_x,
        SMALL,
    ));
    axes.with.push(piece::words(
        left - 20.0 - room(low_y, SMALL).0,
        top + SQUARE - 40.0,
        low_y,
        SMALL,
    ));
    axes.with.push(piece::words(
        left - 20.0 - room(high_y, SMALL).0,
        top + 8.0,
        high_y,
        SMALL,
    ));
    let mut both = Piece::new("axes".to_owned(), "axes".to_owned(), axes);
    both.framing = true;
    pieces.push(both);
    for dot in &chart.dots {
        let x = (f64::from(dot.x) / 1_000.0).mul_add(SQUARE - 24.0, left) + 6.0;
        let y = (f64::from(1_000_u16.saturating_sub(dot.y)) / 1_000.0).mul_add(SQUARE - 24.0, top)
            + 6.0;
        let mut mark = piece::boxed(Kind::Circle, Rect::new(x, y, 14.0, 14.0), "", Colour::Blue);
        mark.form = Some(Form::Start);
        // On the left of its dot when the right has no room for it.
        let wide = room(&dot.label, SMALL).0;
        let at = if x + 20.0 + wide > left + SQUARE - 6.0 {
            x - 8.0 - wide
        } else {
            x + 20.0
        };
        let label = piece::words(at, y - 4.0, &dot.label, SMALL);
        mark.with.push(label);
        let mut piece = Piece::new(format!("dot:{}", dot.label), names.take(&dot.label), mark);
        let number = match (dot.x >= 500, dot.y >= 500) {
            (true, true) => 1,
            (false, true) => 2,
            (false, false) => 3,
            (true, false) => 4,
        };
        piece.holder = Some(format!("quadrant:{number}"));
        piece.brings = std::iter::once("axes".to_owned())
            .chain((1..=4).map(|n| format!("quadrant:{n}")))
            .collect();
        pieces.push(piece);
    }
    pieces
}

/// One thing on a screen, or several side by side, each with its words and its room.
struct Placing {
    pieces: Vec<Piece>,
    names: Names,
    x: f64,
    width: f64,
    y: f64,
}

impl Placing {
    fn add(&mut self, key: String, name: &str, mark: Mark) {
        let mut piece = Piece::new(key, self.names.take(name), mark);
        piece.holder = Some("screen".to_owned());
        self.pieces.push(piece);
    }

    fn across(&mut self, number: u32, words: &[String], height: f64, shape: Option<Form>) {
        let n = count(words.len().max(1));
        let gap = 8.0_f64;
        let width = gap.mul_add(-(n - 1.0), self.width) / n;
        for (i, word) in words.iter().enumerate() {
            let x = (width + gap).mul_add(count(i), self.x);
            let mut mark = piece::boxed(
                Kind::Box,
                Rect::new(x, self.y, width, height),
                &wrap(word, 10),
                Colour::Plain,
            );
            mark.font = Some(SMALL);
            mark.form = shape;
            self.add(format!("widget:{number}:{word}"), word, mark);
        }
        self.y += height + 10.0;
    }

    fn element(&mut self, number: u32, widget: Widget, words: &[String]) {
        let first = words.first().map_or("", String::as_str);
        let key = format!("widget:{number}:{}", widget.word());
        let (x, y, width) = (self.x, self.y, self.width);
        let at = |height: f64| Rect::new(x, y, width, height);
        match widget {
            Widget::Buttons | Widget::Tabs => {
                self.across(
                    number,
                    words,
                    46.0,
                    (widget == Widget::Tabs).then_some(Form::Cell),
                );
            }
            Widget::List => {
                for (i, word) in words.iter().enumerate() {
                    let mark = cell(Rect::new(x, self.y, width, 48.0), word, Colour::Plain);
                    self.add(format!("{key}:{i}"), word, mark);
                    self.y += 48.0;
                }
                self.y += 10.0;
            }
            Widget::Circles => {
                let size = 62.0;
                let mut x = self.x;
                for (i, word) in words.iter().enumerate() {
                    let mut mark = piece::boxed(
                        Kind::Circle,
                        Rect::new(x, self.y, size, size),
                        "",
                        Colour::Yellow,
                    );
                    mark.with
                        .push(piece::words(x + 4.0, self.y + size + 2.0, word, 14));
                    self.add(format!("{key}:{i}:{word}"), word, mark);
                    x += size + 14.0;
                }
                self.y += size + 30.0;
            }
            Widget::Image => {
                let height = (self.width * 0.62).round();
                let mut mark = cell(at(height), first, Colour::Plain);
                // Hills and a sun: a picture, whatever it is of.
                let at =
                    |x: f64, y: f64| (self.width.mul_add(x, self.x), height.mul_add(y, self.y));
                let hills = [
                    at(0.08, 0.92),
                    at(0.36, 0.45),
                    at(0.52, 0.7),
                    at(0.68, 0.55),
                    at(0.92, 0.92),
                ];
                mark.with
                    .push(piece::path(Kind::Line, &hills, Colour::Plain));
                let (sx, sy) = at(0.74, 0.14);
                mark.with.push(piece::boxed(
                    Kind::Circle,
                    Rect::new(sx, sy, 34.0, 34.0),
                    "",
                    Colour::Yellow,
                ));
                mark.label.clear();
                let name = words.first().map_or("image", String::as_str);
                mark.with
                    .push(piece::words(self.x + 8.0, self.y + 8.0, name, SMALL));
                self.add(key, name, mark);
                self.y += height + 10.0;
            }
            Widget::Bar | Widget::Heading | Widget::Button | Widget::Field | Widget::Text => {
                let text = wrap(first, 30);
                let (_, high) = room(&text, FONT);
                let (height, colour) = match widget {
                    Widget::Bar => (56.0, Colour::Blue),
                    Widget::Button => ((high + 22.0).max(48.0), Colour::Blue),
                    Widget::Field => ((high + 22.0).max(48.0), Colour::Plain),
                    _ => (high + 12.0, Colour::Plain),
                };
                let mut mark = if matches!(widget, Widget::Text | Widget::Heading) {
                    piece::words(
                        self.x + 4.0,
                        self.y + 4.0,
                        &text,
                        if widget == Widget::Heading { 24 } else { SMALL },
                    )
                } else {
                    piece::boxed(Kind::Box, at(height), &text, colour)
                };
                if widget == Widget::Bar {
                    mark.form = Some(Form::Cell);
                }
                if widget == Widget::Field {
                    mark.form = Some(Form::Pill);
                }
                self.add(key, first, mark);
                self.y += height + 10.0;
            }
        }
    }
}

pub(super) fn screen(screen: &Screen, origin: Point) -> Vec<Piece> {
    let (width, form, name, inset) = match screen.device {
        Device::Phone => (360.0, Form::Phone, "phone", 44.0),
        Device::Browser => (680.0, Form::Browser, "browser", 52.0),
    };
    let mut placing = Placing {
        pieces: Vec::new(),
        names: Names::default(),
        x: origin.0 + 16.0,
        width: width - 32.0,
        y: origin.1 + inset,
    };
    let frame_name = placing.names.take(name);
    for (number, element) in (1_u32..).zip(&screen.elements) {
        placing.element(number, element.widget, &element.words);
    }
    let height = (placing.y - origin.1 + 30.0).max(if screen.device == Device::Phone {
        width * 1.7
    } else {
        width * 0.6
    });
    let mut mark = piece::boxed(
        Kind::Box,
        Rect::new(origin.0, origin.1, width, height),
        "",
        Colour::Plain,
    );
    mark.form = Some(form);
    let mut frame = Piece::new("screen".to_owned(), frame_name, mark);
    frame.framing = true;
    let mut pieces = vec![frame];
    pieces.append(&mut placing.pieces);
    pieces
}
