//! How large words are, and the small sums every kind of diagram needs.

/// The size words are written at in a diagram: readable on a phone at a comfortable zoom.
pub(super) const FONT: u16 = 20;
/// How wide a letter is, as a part of the size. A little more than the page needs, so words fit.
const LETTER: f64 = 0.56;
/// The height of a line, as a part of the size.
pub(super) const LINE: f64 = 1.25;

pub(super) fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

pub(super) fn letters(text: &str) -> usize {
    text.chars().count()
}

/// How wide one line of words is.
pub(super) fn wide(text: &str, font: u16) -> f64 {
    count(letters(text)) * f64::from(font) * LETTER
}

/// The words on lines of about `most` letters, broken at spaces.
pub(super) fn wrap(text: &str, most: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for written in text.lines() {
        // A line that was written stays a line of its own.
        let start = lines.len();
        for word in written.split_whitespace() {
            let room = lines.len() > start;
            match lines.last_mut() {
                Some(line) if room && letters(line).saturating_add(letters(word)) < most => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
    }
    lines.join("\n")
}

/// The room some lines of words take.
pub(super) fn room(text: &str, font: u16) -> (f64, f64) {
    let width = text.lines().map(|l| wide(l, font)).fold(0.0, f64::max);
    let height = count(text.lines().count()) * f64::from(font) * LINE;
    (width, height)
}

/// The size of the lines of a list.
const ITEM: u16 = 16;

/// What a list's line starts with where it has been broken.
const CARRIED: &str = "\n  ";

/// A list's line on as many lines as it needs to be no wider than `width`.
pub(crate) fn wrap_row(row: &str, width: f64) -> String {
    let letter = wide("x", ITEM);
    let most = (1..u8::MAX)
        .map(usize::from)
        .take_while(|n| count(*n).mul_add(letter, 32.0) <= width)
        .last()
        .unwrap_or(1);
    if letters(row) <= most {
        return row.to_owned();
    }
    wrap(row, most).replace('\n', CARRIED)
}

/// A list's line as it was said.
pub(crate) fn unwrap_row(row: &str) -> String {
    row.replace(CARRIED, " ")
}

/// How large a list has to be for its heading and lines.
pub(crate) fn list_size(heading: &str, rows: &[String]) -> (f64, f64) {
    let widest = rows
        .iter()
        .flat_map(|r| r.lines())
        .map(|line| wide(line, ITEM) + 32.0)
        .fold(wide(heading, FONT) + 36.0, f64::max);
    let lines = count(rows.iter().map(|r| r.lines().count()).sum());
    (step(widest.max(200.0)), lines.mul_add(22.0, 60.0))
}

/// Up to a multiple of twenty, so that things of much the same words line up.
pub(super) fn step(width: f64) -> f64 {
    (width / 20.0).ceil() * 20.0
}
