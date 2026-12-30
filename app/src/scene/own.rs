//! What is wrong with the agent's own drawing, in the terms the agent is held to: things that lie
//! on each other, an arrow through a thing that is not an end, words on a thing, an arrow with an
//! end on nothing, and arrows lying along each other or crossing. A pure function of the board.

use crate::domain::talk::Reason;

use super::things::Thing;
use super::{Point, check, cross};

/// A reason is at least this many words.
const LEAST_WORDS: usize = 2;

/// Two arrows this close and nearly parallel for this long lie along each other.
const ALONG: f64 = 24.0;
const APART: f64 = 6.0;
/// Arrows that cross at less than this many degrees lie along each other, as far as the eye goes.
const CLEAR_ANGLE: f64 = 30.0;
/// One fault of the agent's own drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Own {
    pub(crate) rule: &'static str,
    /// The things, by id. For a pair, in order of id.
    pub(crate) ids: Vec<String>,
    /// Their names, in the same order.
    pub(crate) names: Vec<String>,
    /// What it is, as a sentence that says "would", for the refusal.
    pub(crate) what: String,
}

impl Own {
    pub(crate) fn key(&self) -> (&'static str, &[String]) {
        (self.rule, &self.ids)
    }

    /// Whether a reason can let it through. An arrow with an end on nothing never is.
    pub(crate) fn excusable(&self) -> bool {
        self.rule != "loose_end"
    }
}

fn pair(a: &Thing, b: &Thing, rule: &'static str, what: String) -> Own {
    let mut both = [
        (a.id.clone(), a.name.clone()),
        (b.id.clone(), b.name.clone()),
    ];
    both.sort();
    let [(first, first_name), (second, second_name)] = both;
    Own {
        rule,
        ids: vec![first, second],
        names: vec![first_name, second_name],
        what,
    }
}

pub(crate) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "'"))
}

/// The segments of a path.
fn parts(path: &[Point]) -> Vec<(Point, Point)> {
    path.windows(2)
        .filter_map(|w| match w {
            [a, b] => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

/// The dot product of two vectors.
fn dot(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0.mul_add(b.0, a.1 * b.1)
}

/// The cross product of two vectors.
fn wedge(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0.mul_add(b.1, -(a.1 * b.0))
}

fn minus(a: Point, b: Point) -> (f64, f64) {
    (a.0 - b.0, a.1 - b.1)
}

/// How much of two arrows lies along each other: near parallel and within a few pixels.
fn along_each(a: &[Point], b: &[Point]) -> f64 {
    let mut total = 0.0;
    for (p, q) in parts(a) {
        for (r, s) in parts(b) {
            let (dp, dr) = (minus(q, p), minus(s, r));
            let (la, lb) = (dp.0.hypot(dp.1), dr.0.hypot(dr.1));
            if la < 1.0 || lb < 1.0 {
                continue;
            }
            if wedge(dp, dr).abs() / (la * lb) > 0.05 {
                continue;
            }
            let normal = (-dp.1 / la, dp.0 / la);
            let gap = dot(minus(r, p), normal)
                .abs()
                .max(dot(minus(s, p), normal).abs());
            if gap > APART {
                continue;
            }
            let unit = (dp.0 / la, dp.1 / la);
            let (tr, ts) = (dot(minus(r, p), unit), dot(minus(s, p), unit));
            let from = tr.min(ts).max(0.0);
            let to = tr.max(ts).min(la);
            total += (to - from).max(0.0);
        }
    }
    total
}

/// The angle two crossing segments make, in degrees, from 0 to 90.
fn angle(a: (Point, Point), b: (Point, Point)) -> f64 {
    let (da, db) = (minus(a.1, a.0), minus(b.1, b.0));
    let (la, lb) = (da.0.hypot(da.1), db.0.hypot(db.1));
    if la < 1.0 || lb < 1.0 {
        return 90.0;
    }
    (dot(da, db) / (la * lb)).abs().min(1.0).acos().to_degrees()
}

/// Arrows of the agent's that lie along each other, or cross.
fn arrows(things: &[Thing]) -> Vec<Own> {
    let lines: Vec<&Thing> = things
        .iter()
        .filter(|t| t.mine && t.kind.joins() && t.path.len() >= 2)
        .collect();
    let mut found = Vec::new();
    for (i, a) in lines.iter().enumerate() {
        for b in lines.iter().skip(i.saturating_add(1)) {
            let shared = a
                .ends
                .iter()
                .flatten()
                .any(|end| b.ends.iter().flatten().any(|other| other == end));
            if along_each(&a.path, &b.path) >= ALONG {
                let what = format!("{} would lie along {}", quoted(&a.name), quoted(&b.name));
                found.push(pair(a, b, "along", what));
                continue;
            }
            if shared {
                continue;
            }
            let crossing = parts(&a.path)
                .into_iter()
                .flat_map(|p| parts(&b.path).into_iter().map(move |q| (p, q)))
                .find(|(p, q)| cross(*p, *q));
            if let Some((p, q)) = crossing {
                let rule = if angle(p, q) < CLEAR_ANGLE {
                    "along"
                } else {
                    "crossing"
                };
                let what = if rule == "along" {
                    format!("{} would lie along {}", quoted(&a.name), quoted(&b.name))
                } else {
                    format!("{} would cross {}", quoted(&a.name), quoted(&b.name))
                };
                found.push(pair(a, b, rule, what));
            }
        }
    }
    found
}

/// Every fault of the agent's own drawing on this board.
pub(crate) fn own(things: &[Thing]) -> Vec<Own> {
    let mut found: Vec<Own> = Vec::new();
    for fault in check(things, None, &[]) {
        let ids = fault.ids.as_slice();
        let names = &fault.problem.names;
        let found_one = match (fault.problem.rule, ids, names.as_slice()) {
            ("overlap", [top, under], [top_name, under_name]) => Some((
                "overlap",
                vec![top.clone(), under.clone()],
                format!("{} would lie on {}", quoted(top_name), quoted(under_name)),
            )),
            ("through", [arrow, thing], [arrow_name, thing_name]) => Some((
                "through",
                vec![arrow.clone(), thing.clone()],
                format!(
                    "{} would run through {}",
                    quoted(arrow_name),
                    quoted(thing_name)
                ),
            )),
            ("words", [arrow, other], [arrow_name, other_name]) => Some((
                "words",
                vec![arrow.clone(), other.clone()],
                format!(
                    "the words on {} would lie on {}",
                    quoted(arrow_name),
                    quoted(other_name)
                ),
            )),
            ("loose_end", [arrow], [arrow_name]) => Some((
                "loose_end",
                vec![arrow.clone()],
                format!("{} would have an end on nothing", quoted(arrow_name)),
            )),
            _ => None,
        };
        if let Some((rule, ids, what)) = found_one {
            let mut sorted: Vec<(String, String)> = ids
                .into_iter()
                .map(|id| {
                    let name = things
                        .iter()
                        .find(|t| t.id == id)
                        .map_or_else(String::new, |t| t.name.clone());
                    (id, name)
                })
                .collect();
            sorted.sort();
            let (ids, names): (Vec<String>, Vec<String>) = sorted.into_iter().unzip();
            found.push(Own {
                rule,
                ids,
                names,
                what,
            });
        }
    }
    found.extend(arrows(things));
    found.sort_by(|a, b| a.key().cmp(&b.key()));
    found.dedup_by(|a, b| a.key() == b.key());
    found
}

impl Own {
    /// Whether it is about exactly these two things, by id in order.
    pub(crate) fn is_pair(&self, x: &str, y: &str) -> bool {
        self.pair() == Some((x, y))
    }

    /// The two things, by id in order, when it is about two.
    pub(crate) const fn pair(&self) -> Option<(&str, &str)> {
        match self.ids.as_slice() {
            [a, b] => Some((a.as_str(), b.as_str())),
            _ => None,
        }
    }
}

/// The thing called this, the latest of them.
pub(crate) fn named<'a>(things: &'a [Thing], name: &str) -> Option<&'a Thing> {
    let wanted = name.trim().to_lowercase();
    things
        .iter()
        .rev()
        .find(|t| t.name.trim().to_lowercase() == wanted)
}

/// Whether a reason is a real sentence: not empty and not one word.
pub(crate) fn sentence(why: &str) -> bool {
    why.split_whitespace().count() >= LEAST_WORDS
}

/// The reasons of one call that can be used, and what to tell the agent about the rest.
#[derive(Debug, Default)]
pub(crate) struct Given {
    /// Each pair by id in order, with why.
    pub(crate) pairs: Vec<(String, String, String)>,
    pub(crate) notes: Vec<String>,
}

/// Reads the reasons of a call against the things there are.
pub(crate) fn given(things: &[Thing], reasons: &[Reason]) -> Given {
    let mut given = Given::default();
    for reason in reasons {
        let [a, b] = &reason.things;
        let (Some(first), Some(second)) = (named(things, a), named(things, b)) else {
            given.notes.push(format!(
                "the reason for {} and {} was ignored: both have to be there",
                quoted(a),
                quoted(b)
            ));
            continue;
        };
        if first.id == second.id {
            given.notes.push(format!(
                "the reason for {} was ignored: it needs two different things",
                quoted(a)
            ));
        } else if !sentence(&reason.why) {
            given.notes.push(format!(
                "the reason for {} and {} was ignored: it has to be a sentence of your own",
                quoted(a),
                quoted(b)
            ));
        } else {
            let mut ids = [first.id.clone(), second.id.clone()];
            ids.sort();
            let [x, y] = ids;
            given.pairs.push((x, y, reason.why.trim().to_owned()));
        }
    }
    given
}
