//! Just enough JSON to read a tokenizer's vocabulary and merge list.

/// A value. What is not needed here (true, false, null, fractions) is read and set aside.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Json {
    Text(String),
    Number(i64),
    Items(Vec<Self>),
    Entries(Vec<(String, Self)>),
    Other,
}

/// Deeper than any tokenizer file.
const DEEPEST: u32 = 16;

impl Json {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut reader = Reader {
            chars: text.chars().peekable(),
        };
        reader.value(0)
    }

    pub(super) fn get(&self, key: &str) -> Option<&Self> {
        self.entries()?
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub(super) fn entries(&self) -> Option<&[(String, Self)]> {
        match self {
            Self::Entries(entries) => Some(entries),
            _ => None,
        }
    }

    pub(super) fn items(&self) -> Option<&[Self]> {
        match self {
            Self::Items(items) => Some(items),
            _ => None,
        }
    }

    pub(super) fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub(super) const fn number(&self) -> Option<i64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }
}

struct Reader<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Reader<'_> {
    /// The next character that is not space, left where it is.
    fn look(&mut self) -> Option<char> {
        while self.chars.next_if(|c| c.is_whitespace()).is_some() {}
        self.chars.peek().copied()
    }

    fn take(&mut self, wanted: char) -> bool {
        self.look() == Some(wanted) && self.chars.next().is_some()
    }

    fn value(&mut self, depth: u32) -> Option<Json> {
        if depth > DEEPEST {
            return None;
        }
        let deeper = depth.saturating_add(1);
        match self.look()? {
            '"' => self.string().map(Json::Text),
            '[' => {
                self.chars.next();
                let mut items = Vec::new();
                while !self.take(']') {
                    items.push(self.value(deeper)?);
                    self.take(',');
                }
                Some(Json::Items(items))
            }
            '{' => {
                self.chars.next();
                let mut entries = Vec::new();
                while !self.take('}') {
                    let key = self.string()?;
                    if !self.take(':') {
                        return None;
                    }
                    entries.push((key, self.value(deeper)?));
                    self.take(',');
                }
                Some(Json::Entries(entries))
            }
            _ => {
                let mut word = String::new();
                while let Some(c) = self
                    .chars
                    .next_if(|c| c.is_ascii_alphanumeric() || "+-.".contains(*c))
                {
                    word.push(c);
                }
                (!word.is_empty()).then(|| word.parse().map_or(Json::Other, Json::Number))
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        if !self.take('"') {
            return None;
        }
        let mut text = String::new();
        loop {
            match self.chars.next()? {
                '"' => return Some(text),
                '\\' => text.push(self.escape()?),
                c => text.push(c),
            }
        }
    }

    fn escape(&mut self) -> Option<char> {
        Some(match self.chars.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'u' => {
                let first = self.four()?;
                // Two halves make one character past U+FFFF.
                if (0xD800..0xDC00).contains(&first) {
                    if self.chars.next() != Some('\\') || self.chars.next() != Some('u') {
                        return None;
                    }
                    let second = self.four()?.checked_sub(0xDC00)?;
                    let high = first.checked_sub(0xD800)?.checked_mul(0x400)?;
                    char::from_u32(high.checked_add(second)?.checked_add(0x1_0000)?)?
                } else {
                    char::from_u32(first)?
                }
            }
            other => other,
        })
    }

    fn four(&mut self) -> Option<u32> {
        (0..4).try_fold(0_u32, |all, _| {
            let digit = self.chars.next()?.to_digit(16)?;
            all.checked_mul(16)?.checked_add(digit)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vocabulary_is_read() {
        let all = Json::parse(
            r#"{ "model": { "vocab": {"a\"Ġ😀": 3}, "merges": [["a","b"]], "x": null } }"#,
        );
        let model = all.as_ref().and_then(|all| all.get("model"));
        let first = model
            .and_then(|m| m.get("vocab"))
            .and_then(Json::entries)
            .and_then(<[_]>::first);
        assert_eq!(
            first.map(|(key, id)| (key.as_str(), id.number())),
            Some(("a\"\u{120}\u{1f600}", Some(3)))
        );
        assert!(model.and_then(|m| m.get("merges")).is_some());
    }

    #[test]
    fn what_is_not_json_is_refused() {
        for bad in ["", "{", "[1", r#"{"a" 1}"#, "\"open"] {
            assert_eq!(Json::parse(bad), None, "{bad}");
        }
    }
}
