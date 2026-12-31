//! The board as a small map made of text: what `look` and `board_now` give the agent. A letter for
//! each thing, in a grid of cells, then the arrows and what is wrong. `docs/text-map.md` says why.
//!
//! `map` is pure: the same board and the same letters give the same bytes. The one rule it must
//! never break is that every letter in a map was named to the agent, in that map or an earlier one
//! that arrived.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::page::Form;
use crate::domain::talk::{MOST_QUOTED, STRUCK};

use super::cells::{Cell, cells_of};
use super::check::Fault;
use super::gesture::{self, Meaning};
use super::news::inside;
use super::things::{Thing, ThingKind};
use super::{Point, Rect};

/// The most things one map shows.
pub(crate) const MOST_LISTED: usize = 200;
/// The most faults `off:` carries.
const MOST_OFF: usize = 40;
/// How far a thing is above or below the rest of its row before the map says so.
const OUT_OF_LINE: f64 = 25.0;
/// Middles this near are in line.
const IN_LINE: f64 = 12.0;
/// A run of more empty columns than this is shown as `~`.
const MOST_EMPTY_COLUMNS: usize = 6;
/// How far things have to run into each other to be written `a+b`.
const SLACK: f64 = 3.0;

/// What the plans say, which the board alone does not.
#[derive(Debug, Clone, Default)]
pub(crate) struct Plans {
    /// Shapes that stand where their diagram has them.
    pub(crate) standing: BTreeSet<String>,
    /// Diagrams whose parts have no useful cell, such as sequences and screens.
    pub(crate) listed: BTreeSet<String>,
}

/// Each thing's letter, and the line the agent was last given for it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Letters {
    /// By thing id. Never taken out, so that no letter is used twice.
    given: BTreeMap<String, String>,
    told: BTreeMap<String, String>,
}

impl Letters {
    /// The thing a letter stands for.
    pub(crate) fn id_of(&self, letter: &str) -> Option<&str> {
        let letter = letter.trim().to_ascii_lowercase();
        self.given
            .iter()
            .find(|(_, given)| **given == letter)
            .map(|(id, _)| id.as_str())
    }

    /// The agent has these letters and lines now.
    pub(crate) fn told(&mut self, mapped: &Mapped) {
        self.given.extend(mapped.letters.iter().cloned());
        self.told.extend(mapped.told.iter().cloned());
    }

    /// The lines for these never reached the agent, so they are to be given again.
    pub(crate) fn forget(&mut self, ids: &[String]) {
        for id in ids {
            self.told.remove(id);
        }
    }

    /// The agent's memory was cut.
    pub(crate) fn forget_all(&mut self) {
        self.told.clear();
    }
}

/// What to map.
#[derive(Debug)]
pub(crate) struct Board<'a> {
    pub(crate) things: &'a [Thing],
    /// Only these, as for a close-up. Faults are told of the whole board.
    pub(crate) only: Option<&'a BTreeSet<String>>,
    pub(crate) faults: &'a [Fault],
    pub(crate) plans: &'a Plans,
    pub(crate) letters: &'a Letters,
    /// The agent's things the person put where they are.
    pub(crate) placed: &'a BTreeSet<String>,
    pub(crate) most: usize,
}

/// A map, and what the agent will know once it has it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Mapped {
    pub(crate) text: String,
    letters: Vec<(String, String)>,
    told: Vec<(String, String)>,
    /// The things whose lines are in it.
    pub(crate) named: Vec<String>,
    /// Every letter in it has its line in it.
    pub(crate) complete: bool,
}

/// `a`, `b` … `z`, `aa`, `ab` …
fn letters(mut n: usize) -> String {
    let mut found = Vec::new();
    loop {
        let letter = u8::try_from(n.checked_rem(26).unwrap_or(0)).unwrap_or(0);
        found.push(char::from(b'a'.saturating_add(letter)));
        let Some(next) = n.checked_div(26).and_then(|n| n.checked_sub(1)) else {
            break;
        };
        n = next;
    }
    found.iter().rev().collect()
}

fn flat(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Board text, cut short and quoted so that it can't be taken for anything else.
fn quoted(words: &str) -> String {
    let flat = flat(words);
    let short: String = flat.chars().take(MOST_QUOTED).collect();
    let cut = if short.len() < flat.len() { "…" } else { "" };
    format!("\"{}{cut}\"", short.replace('"', "'"))
}

/// Words that are not quoted still have to stay on their line.
fn plain(words: &str) -> String {
    flat(words)
        .chars()
        .take(MOST_QUOTED)
        .collect::<String>()
        .replace('"', "'")
}

const fn kind_word(thing: &Thing) -> Option<&'static str> {
    match thing.form {
        Some(Form::Database) => return Some("database"),
        Some(Form::Queue) => return Some("queue"),
        Some(Form::Cache) => return Some("cache"),
        Some(Form::Storage) => return Some("storage"),
        Some(Form::Cloud) => return Some("cloud"),
        Some(Form::Person) => return Some("person"),
        Some(Form::Phone) => return Some("phone"),
        Some(Form::Browser) => return Some("browser"),
        Some(Form::Pill | Form::Start | Form::End | Form::Cell) | None => {}
    }
    match thing.kind {
        ThingKind::Circle => Some("circle"),
        ThingKind::Diamond => Some("diamond"),
        ThingKind::Text => Some("text"),
        ThingKind::Image => Some("image"),
        ThingKind::Frame => Some("frame"),
        ThingKind::Path => Some("sketch"),
        _ => None,
    }
}

const fn guessed(meaning: &Meaning) -> Option<&'static str> {
    match meaning {
        Meaning::Circle => Some("circle"),
        Meaning::Arrow { .. } => Some("arrow"),
        Meaning::Line { .. } => Some("line"),
        Meaning::Cross => Some("cross"),
        Meaning::Drawing => None,
    }
}

/// Something that takes a place: everything but arrows and lines.
struct Entry<'a> {
    thing: &'a Thing,
    rect: Rect,
    /// Drawn freehand, and what it was taken for.
    drawing: bool,
    guess: Option<&'static str>,
    /// What it goes round or lies over, when it is a ring or a drawing.
    around: Vec<&'a str>,
}

/// Where an entry is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spot<'a> {
    Grid,
    /// In the list of a diagram whose parts have no useful cell.
    Listed(&'a str),
    /// Only its line: an area, a ring, a drawing round things.
    Off,
}

struct Arrow<'a> {
    thing: &'a Thing,
    ends: [Option<&'a str>; 2],
    mark: &'static str,
}

impl Arrow<'_> {
    const fn loose(&self) -> bool {
        self.ends[0].is_none() || self.ends[1].is_none()
    }

    /// A diagram's own line, such as a timeline's: it joins nothing and says nothing.
    const fn scaffold(&self) -> bool {
        self.thing.diagram.is_some()
            && self.ends[0].is_none()
            && self.ends[1].is_none()
            && self.thing.text.is_none()
    }
}

/// The board sorted out, before any letter is written.
struct Sorted<'a> {
    entries: Vec<Entry<'a>>,
    arrows: Vec<Arrow<'a>>,
    at: BTreeMap<&'a str, usize>,
    /// The id a stroke of a drawing is known by.
    as_one: BTreeMap<&'a str, &'a str>,
    /// What each area holds, in reading order.
    holds: BTreeMap<&'a str, Vec<&'a str>>,
}

fn order(rect: Rect) -> (i32, i32, i32, i32) {
    let from = cells_of(rect).from;
    (
        from.row,
        from.column,
        super::pixel(rect.y),
        super::pixel(rect.x),
    )
}

/// Freehand strokes that make one drawing are one entry, under the first of them.
fn drawings<'a>(things: &'a [Thing], as_one: &mut BTreeMap<&'a str, &'a str>) -> Vec<Entry<'a>> {
    let strokes: Vec<&Thing> = things
        .iter()
        .filter(|t| t.kind == ThingKind::Drawing)
        .collect();
    let paths: Vec<Vec<Point>> = strokes.iter().map(|t| t.path.clone()).collect();
    let mut found: Vec<Entry<'a>> = Vec::new();
    for gesture in gesture::read(&paths) {
        let held: Vec<&Thing> = strokes
            .iter()
            .copied()
            .filter(|t| !as_one.contains_key(t.id.as_str()))
            .filter(|t| gesture.rect.grown(1.0).holds(t.rect.centre()))
            .collect();
        let Some(first) = held.first() else { continue };
        for stroke in &held {
            as_one.insert(&stroke.id, &first.id);
        }
        found.push(Entry {
            thing: first,
            rect: gesture.rect,
            drawing: true,
            guess: guessed(&gesture.meaning),
            around: inside(things, gesture.rect, std::slice::from_ref(&first.id))
                .iter()
                .map(|t| t.id.as_str())
                .collect(),
        });
    }
    // Any stroke no reading took in still shows.
    for stroke in strokes {
        if !as_one.contains_key(stroke.id.as_str()) {
            as_one.insert(&stroke.id, &stroke.id);
            found.push(Entry {
                thing: stroke,
                rect: stroke.rect,
                drawing: true,
                guess: None,
                around: Vec::new(),
            });
        }
    }
    found
}

/// The mark between the two ends, and the ends in the order it reads.
fn joined(thing: &Thing) -> ([Option<&str>; 2], &'static str) {
    let [from, to] = &thing.ends;
    let (from, to) = (from.as_deref(), to.as_deref());
    match (thing.heads.tail, thing.heads.head) {
        (true, true) => ([from, to], "<>"),
        (false, true) => ([from, to], ">"),
        (true, false) => ([to, from], ">"),
        (false, false) => ([from, to], "-"),
    }
}

/// Whether `area` holds `child`: it was put there, or it lies in a frame of the person's.
fn holds(area: &Entry<'_>, child: &Entry<'_>) -> bool {
    let (outer, inner) = (area.thing, child.thing);
    if area.drawing || outer.kind == ThingKind::Ring || outer.id == inner.id {
        return false;
    }
    inner.inside.contains(&outer.id)
        || (!outer.mine
            && outer.hollow
            && (outer.kind.solid() || outer.kind == ThingKind::Frame)
            && area.rect.contains(child.rect)
            && area.rect.width * area.rect.height > child.rect.width * child.rect.height)
}

fn sorted(things: &[Thing]) -> Sorted<'_> {
    let mut as_one = BTreeMap::new();
    let mut entries: Vec<Entry<'_>> = things
        .iter()
        .filter(|t| !t.kind.joins() && t.kind != ThingKind::Drawing)
        .map(|thing| {
            let around = if thing.kind != ThingKind::Ring {
                Vec::new()
            } else if thing.about.is_empty() {
                inside(things, thing.rect, std::slice::from_ref(&thing.id))
                    .iter()
                    .map(|t| t.id.as_str())
                    .collect()
            } else {
                thing.about.iter().map(String::as_str).collect()
            };
            Entry {
                thing,
                rect: thing.rect,
                drawing: false,
                guess: None,
                around,
            }
        })
        .collect();
    entries.extend(drawings(things, &mut as_one));
    entries.sort_by_key(|e| order(e.rect));
    let at: BTreeMap<&str, usize> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.thing.id.as_str(), i))
        .collect();
    let mut held: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for child in &entries {
        let area = |e: &&Entry<'_>| e.rect.width * e.rect.height;
        let parent = entries
            .iter()
            .filter(|e| holds(e, child))
            .min_by(|a, b| area(a).total_cmp(&area(b)));
        if let Some(parent) = parent {
            held.entry(&parent.thing.id)
                .or_default()
                .push(&child.thing.id);
        }
    }
    let arrows = things
        .iter()
        .filter(|t| t.kind.joins())
        .map(|thing| {
            let (ends, mark) = joined(thing);
            let known = |end: Option<&str>| {
                let end = end.map(|id| as_one.get(id).copied().unwrap_or(id))?;
                // The end of an arrow may be another arrow, or gone.
                at.get_key_value(end).map(|(id, _)| *id)
            };
            Arrow {
                thing,
                ends: ends.map(known),
                mark,
            }
        })
        .collect();
    Sorted {
        entries,
        arrows,
        at,
        as_one,
        holds: held,
    }
}

/// Writes a thing's letter, and notes that it was written.
type Write<'w> = dyn FnMut(&str) -> String + 'w;

impl<'a> Sorted<'a> {
    fn entry(&self, id: &str) -> Option<&Entry<'a>> {
        let id = self.as_one.get(id).copied().unwrap_or(id);
        self.at.get(id).and_then(|&i| self.entries.get(i))
    }

    fn spot(&self, entry: &Entry<'a>, plans: &Plans) -> Spot<'a> {
        let thing = entry.thing;
        if let Some(diagram) = thing.diagram.as_deref()
            && plans.listed.contains(diagram)
        {
            return Spot::Listed(diagram);
        }
        let round = !entry.around.is_empty() || thing.kind == ThingKind::Ring;
        if round || self.holds.contains_key(thing.id.as_str()) {
            Spot::Off
        } else {
            Spot::Grid
        }
    }

    /// A thing by its letter, or an arrow by its ends.
    fn refer(&self, id: &str, write: &mut Write<'_>) -> String {
        if let Some(arrow) = self.arrows.iter().find(|a| a.thing.id == id) {
            Self::arrow(arrow, write)
        } else if let Some(entry) = self.entry(id) {
            write(&entry.thing.id)
        } else {
            "?".to_owned()
        }
    }

    fn refer_all(&self, ids: &[&str], write: &mut Write<'_>) -> String {
        let found: Vec<String> = ids.iter().map(|id| self.refer(id, write)).collect();
        found.join(",")
    }

    /// One end of an arrow.
    fn end(end: Option<&str>, write: &mut Write<'_>) -> String {
        end.map_or_else(|| "?".to_owned(), write)
    }

    fn arrow(arrow: &Arrow<'_>, write: &mut Write<'_>) -> String {
        let from = Self::end(arrow.ends[0], write);
        let to = Self::end(arrow.ends[1], write);
        format!("{from}{}{to}", arrow.mark)
    }

    /// The line that names an entry, without its letter.
    fn line(&self, entry: &Entry<'a>, write: &mut Write<'_>) -> String {
        let thing = entry.thing;
        let block = cells_of(entry.rect);
        let area = self.holds.get(thing.id.as_str());
        let mut line = String::new();
        // A ring is named after what it is round, which follows anyway.
        if thing.kind == ThingKind::Ring && thing.name.starts_with("ring around") {
            line.push_str("ring");
        } else {
            line.push_str(&plain(&thing.name));
        }
        if let Some(guess) = entry.guess {
            line.push_str(", guess ");
            line.push_str(guess);
        }
        if let Some(count) = &thing.count {
            line.push_str(" ×");
            line.push_str(count);
        }
        if let Some(words) = &thing.text
            && flat(words).to_lowercase() != flat(&thing.name).to_lowercase()
        {
            line.push(' ');
            line.push_str(&quoted(words));
        }
        if (block.from != block.to || area.is_some() || entry.drawing)
            && thing.kind != ThingKind::Ring
        {
            line.push(' ');
            line.push_str(&block.name());
        }
        if !thing.rows.is_empty() {
            let rows: Vec<String> = thing
                .rows
                .iter()
                .map(|row| {
                    let struck = row.starts_with(STRUCK);
                    let words = row.trim_start_matches(STRUCK);
                    let words = plain(words.strip_prefix("• ").unwrap_or(words));
                    if struck {
                        format!("{words} (struck)")
                    } else {
                        words
                    }
                })
                .collect();
            line.push_str(": ");
            line.push_str(&rows.join("; "));
        }
        if let Some(held) = area {
            line.push_str(": ");
            line.push_str(&self.refer_all(held, write));
        }
        if !entry.around.is_empty() {
            line.push_str(" around ");
            line.push_str(&self.refer_all(&entry.around, write));
        }
        line
    }

    /// The line that goes with an arrow, when there is more to it than its ends, and the arrow
    /// alone.
    fn arrow_line(arrow: &Arrow<'_>, write: &mut Write<'_>) -> (Option<String>, String) {
        let thing = arrow.thing;
        let bare = Self::arrow(arrow, write);
        let words = thing.text.as_deref().filter(|w| !flat(w).is_empty());
        let name = words.or_else(|| arrow.loose().then_some(thing.name.as_str()));
        if name.is_none() && thing.mine {
            return (None, bare);
        }
        let mut line = bare.clone();
        if let Some(name) = name {
            line.push(' ');
            line.push_str(&quoted(name));
        }
        if !thing.mine {
            line.push_str(" theirs");
        }
        (Some(line), bare)
    }
}

/// The arrows as chains: `a>b>c` is one from a to b and one from b to c, `b>c,d` one from b to
/// each.
fn chains(mut left: Vec<(String, String)>) -> Vec<String> {
    let mut found = Vec::new();
    while let Some(first) = left
        .iter()
        .find(|(from, _)| !left.iter().any(|(_, to)| to == from))
        .or_else(|| left.first())
    {
        let mut at = first.0.clone();
        let mut line = at.clone();
        loop {
            let (out, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|(from, _)| *from == at);
            left = rest;
            if out.is_empty() {
                break;
            }
            let targets: Vec<&str> = out.iter().map(|(_, to)| to.as_str()).collect();
            line.push('>');
            line.push_str(&targets.join(","));
            match out.as_slice() {
                [(_, to)] => at.clone_from(to),
                _ => break,
            }
        }
        found.push(line);
    }
    found
}

/// As `chains`, keeping their order, for messages that happen one after another.
fn in_turn(arrows: &[(String, String)]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut last: Option<&str> = None;
    for (from, to) in arrows {
        match found.last_mut() {
            Some(line) if last == Some(from.as_str()) => {
                line.push('>');
                line.push_str(to);
            }
            _ => found.push(format!("{from}>{to}")),
        }
        last = Some(to);
    }
    found
}

fn touching(a: Rect, b: Rect) -> bool {
    a.grown(-SLACK).shared(b.grown(-SLACK)) > 0.0
}

/// The things of one cell: `a+b` lie on each other, `a&b` do not, left to right then top down.
fn in_cell(mut here: Vec<(Rect, String)>) -> String {
    let place = |r: Rect| (super::pixel(r.centre().0), super::pixel(r.centre().1));
    here.sort_by_key(|(rect, _)| place(*rect));
    let mut groups: Vec<Vec<(Rect, String)>> = Vec::new();
    for one in here {
        let (with, apart): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|g| g.iter().any(|(r, _)| touching(*r, one.0)));
        groups = apart;
        let mut group: Vec<(Rect, String)> = with.into_iter().flatten().collect();
        group.push(one);
        group.sort_by_key(|(rect, _)| place(*rect));
        groups.push(group);
    }
    groups.sort_by_key(|g| g.first().map(|(rect, _)| place(*rect)));
    let groups: Vec<String> = groups
        .into_iter()
        .map(|g| {
            g.into_iter()
                .map(|(_, letter)| letter)
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect();
    groups.join("&")
}

/// The name of a column alone.
fn column_name(column: i32) -> String {
    let name = Cell { column, row: 0 }.name();
    name.trim_end_matches(|c: char| c.is_ascii_digit())
        .to_owned()
}

/// The grid: column letters on top, a row of cells for each row number.
fn grid(cells: &BTreeMap<(i32, i32), Vec<(Rect, String)>>) -> Vec<String> {
    let rows: BTreeSet<i32> = cells.keys().map(|(row, _)| *row).collect();
    let used: BTreeSet<i32> = cells.keys().map(|(_, column)| *column).collect();
    let (Some(&top), Some(&left)) = (rows.first(), used.first()) else {
        return Vec::new();
    };
    // Each column shown, or `None` for a long run of empty ones.
    let mut columns: Vec<Option<i32>> = Vec::new();
    let mut before = left;
    for &column in &used {
        let gap = usize::try_from(column.saturating_sub(before).saturating_sub(1)).unwrap_or(0);
        if gap > MOST_EMPTY_COLUMNS {
            columns.push(None);
        } else {
            columns.extend((before.saturating_add(1)..column).map(Some));
        }
        columns.push(Some(column));
        before = column;
    }
    let header: Vec<String> = columns
        .iter()
        .map(|c| c.map_or_else(|| "~".to_owned(), column_name))
        .collect();
    let mut lines = vec![format!("  {}", header.join(" "))];
    let row_line = |row: i32| {
        let found: Vec<String> = columns
            .iter()
            .map(|column| {
                column.map_or_else(
                    || "~".to_owned(),
                    |column| {
                        cells
                            .get(&(row, column))
                            .map_or_else(|| ".".to_owned(), |here| in_cell(here.clone()))
                    },
                )
            })
            .collect();
        format!("{} {}", row.saturating_add(1), found.join(" "))
    };
    let mut before = top;
    for &row in &rows {
        match row.saturating_sub(before) {
            0 | 1 => {}
            2 => lines.push(row_line(before.saturating_add(1))),
            _ => lines.push(format!("{}:{} empty", before.saturating_add(2), row)),
        }
        lines.push(row_line(row));
        before = row;
    }
    lines
}

/// The things that stand clearly higher or lower than the others in their row.
fn out_of_line(sorted: &Sorted<'_>, plans: &Plans, lying: &BTreeSet<&str>) -> Vec<(usize, bool)> {
    let mut rows: BTreeMap<i32, Vec<(usize, f64)>> = BTreeMap::new();
    for (i, entry) in sorted.entries.iter().enumerate() {
        let block = cells_of(entry.rect);
        if entry.thing.kind.solid()
            && block.from == block.to
            && sorted.spot(entry, plans) == Spot::Grid
            && !lying.contains(entry.thing.id.as_str())
        {
            rows.entry(block.from.row)
                .or_default()
                .push((i, entry.rect.centre().1));
        }
    }
    let mut found = Vec::new();
    for row in rows.values_mut() {
        row.sort_by_key(|(i, _)| sorted.entries.get(*i).map(|e| super::pixel(e.rect.x)));
        // The height most of the row is at; of two as large, the one furthest left.
        let level = row
            .iter()
            .rev()
            .max_by_key(|(_, y)| {
                row.iter()
                    .filter(|(_, other)| (other - y).abs() <= IN_LINE)
                    .count()
            })
            .map_or(0.0, |(_, y)| *y);
        for &(i, y) in row.iter() {
            let planned = sorted
                .entries
                .get(i)
                .is_some_and(|e| plans.standing.contains(&e.thing.id));
            if (y - level).abs() >= OUT_OF_LINE && !planned {
                found.push((i, y > level));
            }
        }
    }
    found
}

/// A fault in letters and few words, with its fix when the fix is not plain.
fn fault(sorted: &Sorted<'_>, fault: &Fault, write: &mut Write<'_>) -> String {
    let ids: Vec<String> = fault.ids.iter().map(|id| sorted.refer(id, write)).collect();
    let first = ids.first().cloned().unwrap_or_default();
    let second = ids.get(1).cloned().unwrap_or_default();
    let problem = &fault.problem;
    match problem.rule {
        "missing" => format!(
            "{} not there",
            problem.names.first().map(|n| quoted(n)).unwrap_or_default()
        ),
        "overlap" => format!("{first}/{second} overlap"),
        "covered" => format!("their drawing over {first}"),
        "words" if ids.len() > 1 => format!("{first} words lie on {second}: move {second}"),
        // The other one begins "the words in"; board words can't come before that.
        "words" if problem.what.starts_with("the words in ") => {
            format!("{first} words don't fit: redraw shorter")
        }
        "words" => format!("{first} words missing: redraw shorter"),
        "loose_end" => format!("{first} loose: redraw"),
        "through" => format!("{first} runs through {second}"),
        "crowded" => format!("{first} runs too close to {second}"),
        "beside" => format!("{first} runs too close along {second}"),
        "round" => format!("{first} runs through {second}, which it could go round"),
        "near_words" => format!("{first} words too near {second}"),
        "out_of_view" => format!("{first} out of their view"),
        "ring" => format!(
            "{first} also rings {}: ring each alone",
            ids.get(1..).unwrap_or_default().join(",")
        ),
        rule => format!("{first} {rule}"),
    }
}

/// What a map is made of, besides its names: written once to find which letters it uses, and
/// again with the letters.
struct Body<'a, 'b> {
    board: &'b Board<'a>,
    sorted: &'b Sorted<'a>,
    shown: Vec<usize>,
    arrows: Vec<&'b Arrow<'a>>,
    more: usize,
}

impl Body<'_, '_> {
    fn write(&self, named: &BTreeSet<&str>, write: &mut Write<'_>) -> Vec<String> {
        let (sorted, plans) = (self.sorted, self.board.plans);
        let mut cells: BTreeMap<(i32, i32), Vec<(Rect, String)>> = BTreeMap::new();
        let mut listed: BTreeMap<&str, (Rect, Vec<String>)> = BTreeMap::new();
        let mut off = Vec::new();
        for entry in self.shown.iter().filter_map(|&i| sorted.entries.get(i)) {
            let id = entry.thing.id.as_str();
            match sorted.spot(entry, plans) {
                Spot::Grid => {
                    let from = cells_of(entry.rect).from;
                    cells
                        .entry((from.row, from.column))
                        .or_default()
                        .push((entry.rect, write(id)));
                }
                Spot::Listed(diagram) => {
                    let found = listed.entry(diagram).or_insert((entry.rect, Vec::new()));
                    found.0 = found.0.union(entry.rect);
                    found.1.push(write(id));
                }
                // Its own line says it; when that is not there, this does.
                Spot::Off if !named.contains(id) => off.push(write(id)),
                Spot::Off => {}
            }
        }
        let mut lines = grid(&cells);
        let mut plain_arrows = Vec::new();
        let mut others = Vec::new();
        let mut messages: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
        let mut scaffold: BTreeMap<&str, usize> = BTreeMap::new();
        for arrow in &self.arrows {
            let diagram = arrow.thing.diagram.as_deref();
            if arrow.scaffold() {
                let count = scaffold.entry(diagram.unwrap_or_default()).or_default();
                *count = count.saturating_add(1);
                continue;
            }
            if arrow.mark != ">" || arrow.loose() {
                others.push(Sorted::arrow(arrow, write));
                continue;
            }
            let pair = (
                Sorted::end(arrow.ends[0], write),
                Sorted::end(arrow.ends[1], write),
            );
            match diagram.filter(|d| plans.listed.contains(*d)) {
                Some(diagram) => messages.entry(diagram).or_default().push(pair),
                None => plain_arrows.push(pair),
            }
        }
        for (diagram, (room, ids)) in &listed {
            let lines_of = scaffold.remove(diagram).map_or_else(String::new, |n| {
                format!("; {n} line{}", if n == 1 { "" } else { "s" })
            });
            lines.push(format!(
                "{} {}: {}{lines_of}",
                plain(diagram),
                cells_of(*room).name(),
                ids.join(",")
            ));
        }
        if !off.is_empty() {
            lines.push(format!("also: {}", off.join(",")));
        }
        for (diagram, arrows) in &messages {
            lines.push(format!(
                "{} arrows: {}",
                plain(diagram),
                in_turn(arrows).join("; ")
            ));
        }
        let mut arrows = chains(plain_arrows);
        arrows.extend(others);
        if !arrows.is_empty() {
            lines.push(format!("arrows: {}", arrows.join("; ")));
        }
        let loose: usize = scaffold.values().sum();
        if loose > 0 {
            lines.push(format!("and {loose} lines of the diagrams"));
        }
        if self.more > 0 {
            lines.push(format!("and {} more", self.more));
        }
        lines.push(self.off(write));
        lines
    }

    /// Everything wrong with the whole board, the worst first.
    fn off(&self, write: &mut Write<'_>) -> String {
        let sorted = self.sorted;
        let faults = self.board.faults;
        let mut found: Vec<String> = faults
            .iter()
            .take(MOST_OFF)
            .map(|f| fault(sorted, f, write))
            .collect();
        let lying: BTreeSet<&str> = faults
            .iter()
            .filter(|f| f.problem.rule == "overlap")
            .flat_map(|f| f.ids.iter().map(String::as_str))
            .collect();
        found.extend(
            out_of_line(sorted, self.board.plans, &lying)
                .into_iter()
                .filter_map(|(i, low)| {
                    let entry = sorted.entries.get(i)?;
                    let way = if low { "low" } else { "high" };
                    Some(format!("{} {way}", write(&entry.thing.id)))
                }),
        );
        let more = faults
            .len()
            .saturating_sub(MOST_OFF)
            .saturating_add(found.len().saturating_sub(MOST_OFF));
        found.truncate(MOST_OFF);
        if more > 0 {
            found.push(format!("and {more} more"));
        }
        if found.is_empty() {
            "off: nothing".to_owned()
        } else {
            format!("off: {}", found.join("; "))
        }
    }
}

/// The lines that name things, then which of them are of what kind and which are the person's.
struct Names {
    lines: Vec<String>,
    told: Vec<(String, String)>,
    named: Vec<String>,
}

fn names(
    sorted: &Sorted<'_>,
    used: &[usize],
    arrows: &[&Arrow<'_>],
    letter_of: &BTreeMap<&str, String>,
    (known, placed): (&Letters, &BTreeSet<String>),
) -> Names {
    let mut found = Names {
        lines: Vec::new(),
        told: Vec::new(),
        named: Vec::new(),
    };
    let mut write = |id: &str| letter_of.get(id).cloned().unwrap_or_else(|| "?".to_owned());
    let mut kinds: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut theirs = Vec::new();
    let mut put = Vec::new();
    let mut entries: Vec<(&str, &Entry<'_>)> = used
        .iter()
        .filter_map(|&i| sorted.entries.get(i))
        .filter_map(|e| Some((letter_of.get(e.thing.id.as_str())?.as_str(), e)))
        .collect();
    entries.sort_by_key(|(letter, _)| (letter.len(), *letter));
    for (letter, entry) in entries {
        let id = &entry.thing.id;
        let line = sorted.line(entry, &mut write);
        let kind = kind_word(entry.thing).filter(|_| !entry.drawing);
        let signature = format!(
            "{line}|{}|{}|{}",
            kind.unwrap_or(""),
            entry.thing.mine,
            placed.contains(&entry.thing.id)
        );
        if known.told.get(id) == Some(&signature) {
            continue;
        }
        found.lines.push(format!("{letter} {line}"));
        if let Some(kind) = kind {
            kinds.entry(kind).or_default().push(letter.to_owned());
        }
        if !entry.thing.mine {
            theirs.push(letter.to_owned());
        } else if placed.contains(id) {
            put.push(letter.to_owned());
        }
        found.named.push(id.clone());
        found.told.push((id.clone(), signature));
    }
    for arrow in arrows.iter().filter(|a| !a.scaffold()) {
        let id = &arrow.thing.id;
        let (line, bare) = Sorted::arrow_line(arrow, &mut write);
        let signature = line.clone().unwrap_or_else(|| bare.clone());
        let before = known.told.get(id);
        if before == Some(&signature) {
            continue;
        }
        match line {
            Some(line) => found.lines.push(line),
            // It had words, and has none now.
            None if before.is_some_and(|b| b.contains('"')) => {
                found.lines.push(format!("{bare} \"\""));
            }
            None => {}
        }
        found.named.push(id.clone());
        found.told.push((id.clone(), signature));
    }
    for (kind, ids) in kinds {
        found.lines.push(format!("{kind}: {}", ids.join(",")));
    }
    if !theirs.is_empty() {
        found.lines.push(format!("theirs: {}", theirs.join(",")));
    }
    // Where these are is theirs; what is on them is still yours.
    if !put.is_empty() {
        found.lines.push(format!("put: {}", put.join(",")));
    }
    found
}

/// The board as text.
pub(crate) fn map(board: &Board<'_>) -> Mapped {
    let sorted = sorted(board.things);
    let within = |id: &str| board.only.is_none_or(|only| only.contains(id));
    let mut shown: Vec<usize> = (0..sorted.entries.len())
        .filter(|&i| sorted.entries.get(i).is_some_and(|e| within(&e.thing.id)))
        .collect();
    let mut arrows: Vec<&Arrow<'_>> = sorted
        .arrows
        .iter()
        .filter(|a| within(&a.thing.id))
        .collect();
    let all = shown.len().saturating_add(arrows.len());
    shown.truncate(board.most);
    arrows.truncate(board.most.saturating_sub(shown.len()));
    let more = all.saturating_sub(shown.len()).saturating_sub(arrows.len());
    let body = Body {
        board,
        sorted: &sorted,
        shown,
        arrows,
        more,
    };
    // Which things the map speaks of, and then what their lines speak of.
    let mut used: BTreeSet<usize> = body.shown.iter().copied().collect();
    let note = |id: &str, used: &mut BTreeSet<usize>| {
        if let Some(&i) = sorted.at.get(id) {
            used.insert(i);
        }
        String::new()
    };
    body.write(&BTreeSet::new(), &mut |id| note(id, &mut used));
    for arrow in &body.arrows {
        Sorted::arrow(arrow, &mut |id| note(id, &mut used));
    }
    let mut waiting: Vec<usize> = used.iter().copied().collect();
    while let Some(entry) = waiting.pop().and_then(|i| sorted.entries.get(i)) {
        let mut found = BTreeSet::new();
        sorted.line(entry, &mut |id| note(id, &mut found));
        waiting.extend(found.into_iter().filter(|i| used.insert(*i)));
    }
    // New things get the next letters, in reading order, which is the order of the entries.
    let mut letter_of: BTreeMap<&str, String> = BTreeMap::new();
    let mut given = Vec::new();
    let mut next = board.letters.given.len();
    for entry in used.iter().filter_map(|&i| sorted.entries.get(i)) {
        let id = entry.thing.id.as_str();
        let letter = board.letters.given.get(id).cloned().unwrap_or_else(|| {
            let letter = letters(next);
            next = next.saturating_add(1);
            given.push((id.to_owned(), letter.clone()));
            letter
        });
        letter_of.insert(id, letter);
    }
    let used: Vec<usize> = used.into_iter().collect();
    let named = names(
        &sorted,
        &used,
        &body.arrows,
        &letter_of,
        (board.letters, board.placed),
    );
    let ids: BTreeSet<&str> = named.named.iter().map(String::as_str).collect();
    let complete = used
        .iter()
        .filter_map(|&i| sorted.entries.get(i))
        .all(|e| ids.contains(e.thing.id.as_str()));
    let mut lines = named.lines;
    lines.extend(body.write(&ids, &mut |id| {
        letter_of.get(id).cloned().unwrap_or_else(|| "?".to_owned())
    }));
    Mapped {
        text: lines.join("\n"),
        letters: given,
        told: named.told,
        named: named.named,
        complete,
    }
}

/// `a>b` said as a name: the two ends of an arrow, by their letters.
pub(crate) fn ends_said(name: &str) -> Option<(&str, &str)> {
    ["<>", "->", ">", "-"]
        .iter()
        .find_map(|mark| name.trim().split_once(mark))
        .map(|(a, b)| (a.trim(), b.trim()))
}
