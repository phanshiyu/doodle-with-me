//! `sequenceDiagram`: who takes part and what passes between them, in order.

use crate::domain::page::Head;

use super::super::doc::{BlockKind, Event, Message, NoteSide, Participant, Sequence};
use super::{Line, MOST_LINKS, Skipped, label, word};

/// The most who take part.
const MOST_PEOPLE: usize = 12;
/// The most areas inside each other.
const MOST_DEEP: usize = 4;

/// The arrows, the longer ones first, each with whether it is dashed and its head.
const ARROWS: [(&str, bool, Head); 8] = [
    ("-->>", true, Head::Arrow),
    ("->>", false, Head::Arrow),
    ("--x", true, Head::Bar),
    ("-x", false, Head::Bar),
    ("--)", true, Head::Arrow),
    ("-)", false, Head::Arrow),
    ("-->", true, Head::None),
    ("->", false, Head::None),
];

#[derive(Debug, Default)]
struct Reading {
    sequence: Sequence,
    open: Vec<BlockKind>,
    links: usize,
}

impl Reading {
    /// The id of who is named, adding them if new.
    fn person(&mut self, name: &str) -> Option<String> {
        let name = name.trim();
        if name.is_empty() || name.len() > 60 {
            return None;
        }
        let known = self
            .sequence
            .people
            .iter()
            .find(|p| p.id == name || p.label == name);
        if let Some(known) = known {
            return Some(known.id.clone());
        }
        if self.sequence.people.len() >= MOST_PEOPLE {
            return None;
        }
        self.sequence.people.push(Participant {
            id: name.to_owned(),
            label: label(name),
            actor: false,
        });
        Some(name.to_owned())
    }

    fn declare(&mut self, rest: &str, actor: bool) -> bool {
        let (id, words) = match rest.split_once(" as ") {
            Some((id, words)) => (id.trim(), Some(label(words))),
            None => (rest.trim(), None),
        };
        let Some(id) = self.person(id) else {
            return false;
        };
        if let Some(person) = self.sequence.people.iter_mut().find(|p| p.id == id) {
            person.actor |= actor;
            if let Some(words) = words {
                person.label = words;
            }
        }
        true
    }

    fn message(&mut self, text: &str) -> bool {
        let (head_part, words) = text.split_once(':').unwrap_or((text, ""));
        let found = ARROWS
            .iter()
            .filter_map(|(arrow, dashed, head)| {
                head_part.find(arrow).map(|at| (at, *arrow, *dashed, *head))
            })
            // The first one in the line, and of those the longest.
            .min_by_key(|(at, arrow, _, _)| (*at, 4_usize.saturating_sub(arrow.len())));
        let Some((at, arrow, dashed, head)) = found else {
            return false;
        };
        let from = head_part.get(..at).unwrap_or_default();
        let mut to = head_part
            .get(at.saturating_add(arrow.len())..)
            .unwrap_or_default()
            .trim();
        let (activate, deactivate) = (to.starts_with('+'), to.starts_with('-'));
        to = to.trim_start_matches(['+', '-']);
        if self.links >= MOST_LINKS {
            return false;
        }
        let (Some(from), Some(to)) = (self.person(from), self.person(to)) else {
            return false;
        };
        self.links = self.links.saturating_add(1);
        self.sequence.events.push(Event::Message(Message {
            from,
            to,
            text: label(words),
            dashed,
            head,
            activate,
            deactivate,
        }));
        true
    }

    fn note(&mut self, rest: &str) -> bool {
        let Some((place, words)) = rest.split_once(':') else {
            return false;
        };
        let place = place.trim();
        let (side, names) = if let Some(names) = place.strip_prefix("over ") {
            (NoteSide::Over, names)
        } else if let Some(names) = place.strip_prefix("left of ") {
            (NoteSide::Left, names)
        } else if let Some(names) = place.strip_prefix("right of ") {
            (NoteSide::Right, names)
        } else {
            return false;
        };
        let over: Vec<String> = names
            .split(',')
            .take(2)
            .filter_map(|n| self.person(n))
            .collect();
        if over.is_empty() || self.links >= MOST_LINKS {
            return false;
        }
        self.links = self.links.saturating_add(1);
        self.sequence.events.push(Event::Note {
            side,
            over,
            text: label(words),
        });
        true
    }

    fn opening(&mut self, kind: BlockKind, text: &str) -> bool {
        if self.open.len() >= MOST_DEEP || self.links >= MOST_LINKS {
            return false;
        }
        self.links = self.links.saturating_add(1);
        self.open.push(kind);
        self.sequence.events.push(Event::Open {
            kind,
            text: label(text),
        });
        true
    }

    fn line(&mut self, text: &str) -> bool {
        let (start, rest) = word(text);
        match start {
            "participant" => self.declare(rest, false),
            "actor" => self.declare(rest, true),
            "autonumber" => true,
            "Note" | "note" => self.note(rest),
            "alt" => self.opening(BlockKind::Alt, rest),
            "opt" => self.opening(BlockKind::Opt, rest),
            "loop" => self.opening(BlockKind::Loop, rest),
            "par" => self.opening(BlockKind::Par, rest),
            "else" | "and" => {
                let inside = matches!(self.open.last(), Some(BlockKind::Alt | BlockKind::Par));
                if inside {
                    self.sequence.events.push(Event::Else { text: label(rest) });
                }
                inside
            }
            "end" => {
                let inside = self.open.pop().is_some();
                if inside {
                    self.sequence.events.push(Event::Close);
                }
                inside
            }
            "activate" | "deactivate" => {
                let Some(id) = self.person(rest) else {
                    return false;
                };
                self.sequence.events.push(if start == "activate" {
                    Event::Activate(id)
                } else {
                    Event::Deactivate(id)
                });
                true
            }
            _ => self.message(text),
        }
    }
}

pub(super) fn read(
    lines: &[Line<'_>],
    title: &mut Option<String>,
    skipped: &mut Skipped,
) -> Sequence {
    let mut reading = Reading::default();
    for line in lines {
        let (start, rest) = word(line.text);
        if start == "title" || start == "title:" {
            *title = Some(label(rest));
        } else if !reading.line(line.text) {
            skipped.say(line.number, "this is not a message, a note or a known line");
        }
    }
    for _ in &reading.open {
        reading.sequence.events.push(Event::Close);
    }
    reading.sequence
}
