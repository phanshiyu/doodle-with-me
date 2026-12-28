//! Changes a JSON file in place: an item goes in or comes out, and every other byte stays as it
//! was. Writing the file out again from its values would reorder and reformat what is the user's.

/// Where something is in the text, from its first byte to after its last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Node {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    Object(Vec<Member>),
    Array(Vec<Node>),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Member {
    pub(super) key: String,
    pub(super) key_start: usize,
    pub(super) value: Node,
}

impl Node {
    /// The member of this name. With two of them the last counts, as it does when read.
    pub(super) fn get(&self, name: &str) -> Option<&Self> {
        match &self.kind {
            Kind::Object(members) => members
                .iter()
                .rev()
                .find(|member| member.key == name)
                .map(|member| &member.value),
            Kind::Array(_) | Kind::Other => None,
        }
    }

    pub(super) fn items(&self) -> &[Self] {
        match &self.kind {
            Kind::Array(items) => items,
            Kind::Object(_) | Kind::Other => &[],
        }
    }

    pub(super) fn members(&self) -> &[Member] {
        match &self.kind {
            Kind::Object(members) => members,
            Kind::Array(_) | Kind::Other => &[],
        }
    }

    /// The text of this value.
    pub(super) fn of<'a>(&self, text: &'a str) -> &'a str {
        text.get(self.start..self.end).unwrap_or_default()
    }
}

/// The text as a tree of places. `None` unless it is whole, strict JSON.
pub(super) fn parse(text: &str) -> Option<Node> {
    // Whether it is JSON at all is left to the library. Below, only the places are found.
    serde_json::from_str::<serde_json::Value>(text).ok()?;
    let mut reader = Reader {
        bytes: text.as_bytes(),
        text,
        at: 0,
    };
    reader.value()
}

struct Reader<'a> {
    bytes: &'a [u8],
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.step();
        }
        self.bytes.get(self.at).copied()
    }

    const fn step(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    /// Past the string that starts here.
    fn string(&mut self) -> Option<()> {
        self.step();
        loop {
            match self.bytes.get(self.at)? {
                b'"' => break,
                b'\\' => self.step(),
                _ => {}
            }
            self.step();
        }
        self.step();
        Some(())
    }

    fn value(&mut self) -> Option<Node> {
        let first = self.peek()?;
        let start = self.at;
        let kind = match first {
            b'{' => {
                self.step();
                let mut members = Vec::new();
                while self.peek()? != b'}' {
                    if self.peek()? == b',' {
                        self.step();
                    }
                    self.peek()?;
                    let key_start = self.at;
                    self.string()?;
                    let key = serde_json::from_str(self.text.get(key_start..self.at)?).ok()?;
                    // The colon.
                    self.peek()?;
                    self.step();
                    let value = self.value()?;
                    members.push(Member {
                        key,
                        key_start,
                        value,
                    });
                }
                self.step();
                Kind::Object(members)
            }
            b'[' => {
                self.step();
                let mut items = Vec::new();
                while self.peek()? != b']' {
                    if self.peek()? == b',' {
                        self.step();
                    }
                    items.push(self.value()?);
                }
                self.step();
                Kind::Array(items)
            }
            b'"' => {
                self.string()?;
                Kind::Other
            }
            _ => {
                while self
                    .bytes
                    .get(self.at)
                    .is_some_and(|byte| !b",]} \t\r\n".contains(byte))
                {
                    self.step();
                }
                Kind::Other
            }
        };
        Some(Node {
            start,
            end: self.at,
            kind,
        })
    }
}

/// The blanks the line holding this place starts with.
fn indent_at(text: &str, at: usize) -> &str {
    let before = text.get(..at).unwrap_or_default();
    let line = before.rsplit_once('\n').map_or(before, |(_, line)| line);
    let blank = line.len().saturating_sub(line.trim_start().len());
    line.get(..blank).unwrap_or_default()
}

/// One step of indentation as this file does it.
fn unit(text: &str) -> &str {
    text.lines()
        .map(|line| {
            let blank = line.len().saturating_sub(line.trim_start().len());
            line.get(..blank).unwrap_or_default()
        })
        .find(|blank| !blank.is_empty())
        .unwrap_or("  ")
}

fn replace(text: &str, from: usize, to: usize, with: &str) -> Option<String> {
    Some(format!("{}{with}{}", text.get(..from)?, text.get(to..)?))
}

/// The text with `item` added at the end of the object or array `into`. The item is written with
/// two blanks a step, a member with its name, and is indented to suit the file.
pub(super) fn append(text: &str, into: &Node, item: &str) -> Option<String> {
    let outer = indent_at(text, into.start);
    let step = unit(text);
    let inner = format!("{outer}{step}");
    let item: Vec<String> = item
        .lines()
        .map(|line| {
            let words = line.trim_start_matches(' ');
            let steps = line.len().saturating_sub(words.len()) / 2;
            format!("{}{words}", step.repeat(steps))
        })
        .collect();
    let item = item.join(&format!("\n{inner}"));
    let last = match &into.kind {
        Kind::Object(members) => members.last().map(|member| member.value.end),
        Kind::Array(items) => items.last().map(|item| item.end),
        Kind::Other => return None,
    };
    last.map_or_else(
        || {
            replace(
                text,
                into.start.saturating_add(1),
                into.end.saturating_sub(1),
                &format!("\n{inner}{item}\n{outer}"),
            )
        },
        |end| replace(text, end, end, &format!(",\n{inner}{item}")),
    )
}

/// The text without the `index`th item of `from`: what [`append`] put in comes out again.
pub(super) fn remove(text: &str, from: &Node, index: usize) -> Option<String> {
    let places: Vec<(usize, usize)> = match &from.kind {
        Kind::Object(members) => members
            .iter()
            .map(|member| (member.key_start, member.value.end))
            .collect(),
        Kind::Array(items) => items.iter().map(|item| (item.start, item.end)).collect(),
        Kind::Other => return None,
    };
    let &(start, end) = places.get(index)?;
    if places.len() == 1 {
        let inside = from.end.saturating_sub(1);
        return replace(text, from.start.saturating_add(1), inside, "");
    }
    match index.checked_sub(1) {
        Some(before) => replace(text, places.get(before)?.1, end, ""),
        None => replace(text, start, places.get(1)?.0, ""),
    }
}
