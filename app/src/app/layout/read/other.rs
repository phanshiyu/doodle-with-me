//! `timeline`, `grid`, `quadrantChart` and `screen`.

use super::super::doc::{
    Device, Dot, Element, Grid, List, Period, Quadrants, Row, Screen, Timeline, Widget,
};
use super::{Line, MOST_PARTS, Skipped, label, word};

/// The most of one row, list or bar.
const MOST_ACROSS: usize = 6;
/// The most lines under one period.
const MOST_EVENTS: usize = 6;

pub(super) fn timeline(
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Timeline {
    let mut timeline = Timeline::default();
    for line in lines {
        let (start, rest) = word(line.text);
        if start == "title" {
            *title = Some(label(rest));
        } else if start == "section" {
            timeline.sections.push(label(rest));
        } else {
            let mut parts = line.text.split(" : ").flat_map(|p| p.split(": "));
            let first = parts.next().unwrap_or_default().trim().to_owned();
            let events: Vec<String> = parts
                .map(label)
                .filter(|e| !e.is_empty())
                .take(MOST_EVENTS)
                .collect();
            if let Some(more) = line.text.strip_prefix(':') {
                // More of the period above.
                match timeline.periods.last_mut() {
                    Some(last) if last.events.len() < MOST_EVENTS => last.events.push(label(more)),
                    _ => skipped.say(line.number, "there is no period above to add this to"),
                }
            } else if timeline.periods.len() >= MOST_PARTS / 4 {
                skipped.say(line.number, "too many periods; this one is left out");
            } else {
                timeline.periods.push(Period {
                    label: label(first.trim_end_matches(':')),
                    events,
                    section: timeline.sections.len().checked_sub(1),
                });
            }
        }
    }
    timeline
}

fn cells(text: &str) -> Vec<String> {
    text.split('|').take(MOST_ACROSS).map(label).collect()
}

/// As `cells`, saying what is past the last column there is room for.
fn row_of(text: &str, line: usize, skipped: &mut Skipped) -> Vec<String> {
    let past: Vec<&str> = text.split('|').skip(MOST_ACROSS).collect();
    if !past.is_empty() {
        let why = format!(
            "a row holds {MOST_ACROSS} cells; left out: {}",
            past.join(" | ")
        );
        skipped.say(line, &why);
    }
    cells(text)
}

/// `columns: Postgres | Cassandra`, then a line for each row: `Writes: one | many`, or `: a | b`
/// for a row without a heading.
pub(super) fn grid(lines: &[Line<'_>], title: &mut Option<String>, skipped: &mut Skipped) -> Grid {
    let mut grid = Grid::default();
    for line in lines {
        let (start, rest) = word(line.text);
        if start == "title" {
            *title = Some(label(rest));
        } else if let Some(columns) = line.text.strip_prefix("columns") {
            let columns = columns.trim_start().trim_start_matches(':');
            grid.columns = row_of(columns, line.number, skipped);
        } else if grid.rows.len() >= 12 {
            skipped.say(line.number, "too many rows; this one is left out");
        } else if let Some((head, rest)) = line.text.split_once(':') {
            grid.rows.push(Row {
                head: label(head),
                cells: row_of(rest, line.number, skipped),
            });
        } else if line.text.contains('|') {
            grid.rows.push(Row {
                head: String::new(),
                cells: row_of(line.text, line.number, skipped),
            });
        } else {
            skipped.say(line.number, "a row is written as heading: one | two");
        }
    }
    grid
}

fn thousandths(text: &str) -> Option<u16> {
    let value: f64 = text.trim().parse().ok()?;
    let scaled = (value.clamp(0.0, 1.0) * 1_000.0).round();
    format!("{scaled}").parse().ok()
}

fn ends(text: &str) -> [String; 2] {
    match text.split_once("-->") {
        Some((low, high)) => [label(low), label(high)],
        None => [label(text), String::new()],
    }
}

pub(super) fn quadrants(
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Quadrants {
    let mut chart = Quadrants::default();
    for line in lines {
        let (start, rest) = word(line.text);
        let done = match start {
            "title" => {
                *title = Some(label(rest));
                true
            }
            "x-axis" => {
                chart.x = ends(rest);
                true
            }
            "y-axis" => {
                chart.y = ends(rest);
                true
            }
            "quadrant-1" | "quadrant-2" | "quadrant-3" | "quadrant-4" => {
                let at = match start {
                    "quadrant-1" => 0,
                    "quadrant-2" => 1,
                    "quadrant-3" => 2,
                    _ => 3,
                };
                chart.names.get_mut(at).is_some_and(|name| {
                    *name = label(rest);
                    true
                })
            }
            _ => line.text.split_once(':').is_some_and(|(name, place)| {
                let place = place.trim().trim_start_matches('[').trim_end_matches(']');
                let Some((x, y)) = place.split_once(',') else {
                    return false;
                };
                let (Some(x), Some(y)) = (thousandths(x), thousandths(y)) else {
                    return false;
                };
                let room = chart.dots.len() < 24;
                if room {
                    chart.dots.push(Dot {
                        label: label(name),
                        x,
                        y,
                    });
                }
                room
            }),
        };
        if !done {
            skipped.say(line.number, "a point is written as Name: [0.3, 0.7]");
        }
    }
    chart
}

/// `list Heading`, then a line each: `- words`, or `- ~~words~~` for one that is struck out.
pub(super) fn lists(
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Vec<List> {
    let mut lists: Vec<List> = Vec::new();
    for line in lines {
        let (start, rest) = word(line.text);
        if start == "title" {
            *title = Some(label(rest));
        } else if start == "list" && lists.len() < MOST_ACROSS {
            lists.push(List {
                heading: label(rest),
                lines: Vec::new(),
            });
        } else if let (Some(item), Some(list)) = (line.text.strip_prefix('-'), lists.last_mut())
            && list.lines.len() < 16
        {
            let item = item.trim();
            let struck = item.strip_prefix("~~").and_then(|i| i.strip_suffix("~~"));
            list.lines
                .push(struck.map_or_else(|| label(item), |item| format!("~{}", label(item))));
        } else {
            skipped.say(
                line.number,
                "a list is `list Heading`, then `- words` lines",
            );
        }
    }
    lists
}

fn widget(word: &str) -> Option<Widget> {
    Some(match word {
        "bar" | "header" => Widget::Bar,
        "text" => Widget::Text,
        "heading" => Widget::Heading,
        "image" | "picture" | "photo" | "video" => Widget::Image,
        "field" | "input" | "search" => Widget::Field,
        "button" => Widget::Button,
        "buttons" | "row" => Widget::Buttons,
        "list" => Widget::List,
        "circles" | "stories" | "avatars" => Widget::Circles,
        "tabs" => Widget::Tabs,
        _ => return None,
    })
}

/// `screen phone`, then one element a line: `button Post`, `buttons Like | Comment | Share`.
pub(super) fn screen(
    first: &str,
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Screen {
    let mut screen = Screen {
        device: if first.trim() == "browser" {
            Device::Browser
        } else {
            Device::Phone
        },
        elements: Vec::new(),
    };
    for line in lines {
        let (start, rest) = word(line.text);
        if start == "title" {
            *title = Some(label(rest));
            continue;
        }
        let Some(widget) = widget(start.trim_end_matches(':')) else {
            skipped.say(
                line.number,
                "a screen has bar, heading, text, image, field, button, buttons, list, circles \
                 and tabs",
            );
            continue;
        };
        if screen.elements.len() >= 24 {
            skipped.say(line.number, "too much for one screen; this is left out");
            continue;
        }
        let mut words = if matches!(
            widget,
            Widget::Buttons | Widget::List | Widget::Circles | Widget::Tabs
        ) {
            cells(rest)
        } else {
            vec![label(rest)]
        };
        words.retain(|w| !w.is_empty());
        if words.is_empty() {
            words.push(widget.word().to_owned());
        }
        screen.elements.push(Element { widget, words });
    }
    screen
}
