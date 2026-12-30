//! The text Godot keeps scenes, resources and settings in, read as data.
//!
//! Every part keeps its place in the text, so that one can be replaced and
//! the rest stays as it is, byte by byte.

use std::ops::Range;

/// Where something is in the text.
pub(crate) type Span = Range<usize>;

/// `key = value`, of a header or of the lines after it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    pub key: Span,
    pub value: Span,
}

/// A header such as `[node name="Hero" type="Node2D"]` and what follows it.
/// What comes before the first header is a section without a tag.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Section {
    pub tag: Span,
    pub attributes: Vec<Entry>,
    pub entries: Vec<Entry>,
}

#[derive(Debug)]
pub(crate) struct Text {
    pub source: String,
    pub sections: Vec<Section>,
}

/// The line, from one, where a text stops being one Godot writes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Malformed(pub usize);

struct Reader<'t> {
    source: &'t str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.at).copied()
    }

    /// Where the text stops being one Godot writes, at the byte `at`. It reads everything
    /// before it, so it is asked only of a text that is refused.
    fn broken_at(&self, at: usize) -> Malformed {
        let read = self.source.as_bytes().iter().take(at);
        Malformed(read.filter(|byte| **byte == b'\n').count() + 1)
    }

    fn broken(&self) -> Malformed {
        self.broken_at(self.at)
    }

    fn skip(&mut self, held: impl Fn(u8) -> bool) {
        while self.peek().is_some_and(&held) {
            self.at += 1;
        }
    }

    /// Past the end of the line.
    fn line(&mut self) {
        self.skip(|byte| byte != b'\n');
        self.at += usize::from(self.peek().is_some());
    }

    /// Past a text between quotes.
    fn quoted(&mut self) -> Result<(), Malformed> {
        let start = self.at;
        self.at += 1;
        loop {
            match self.peek().ok_or_else(|| self.broken_at(start))? {
                b'"' => break,
                b'\\' => self.at += 2,
                _ => self.at += 1,
            }
        }
        self.at += 1;
        Ok(())
    }

    /// A value up to the first byte that `ends` it outside every bracket.
    fn value(&mut self, ends: impl Fn(u8) -> bool) -> Result<Span, Malformed> {
        let start = self.at;
        let mut depth = 0_usize;
        while let Some(byte) = self.peek() {
            if depth == 0 && ends(byte) {
                break;
            }
            match byte {
                b'"' => {
                    self.quoted()?;
                    continue;
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth = depth.checked_sub(1).ok_or_else(|| self.broken_at(start))?;
                }
                _ => {}
            }
            self.at += 1;
        }
        if depth > 0 || self.at > self.source.len() {
            return Err(self.broken_at(start));
        }
        Ok(start..self.at)
    }

    fn header(&mut self) -> Result<Section, Malformed> {
        self.at += 1;
        let start = self.at;
        self.skip(|byte| !matches!(byte, b']' | b' ' | b'\t' | b'\n'));
        let mut section = Section {
            tag: start..self.at,
            ..Section::default()
        };
        loop {
            self.skip(|byte| byte.is_ascii_whitespace());
            match self.peek().ok_or_else(|| self.broken())? {
                b']' => break,
                _ => {
                    let start = self.at;
                    self.skip(|byte| !matches!(byte, b'=' | b']' | b'\n'));
                    if self.peek() != Some(b'=') {
                        return Err(self.broken());
                    }
                    let key = start..self.at;
                    self.at += 1;
                    // Godot writes `binds= [..]`, with the space.
                    self.skip(|byte| byte == b' ' || byte == b'\t');
                    let value = self.value(|byte| byte == b']' || byte.is_ascii_whitespace())?;
                    section.attributes.push(Entry { key, value });
                }
            }
        }
        self.line();
        Ok(section)
    }

    fn entry(&mut self) -> Result<Entry, Malformed> {
        let start = self.at;
        loop {
            match self.peek() {
                Some(b'=') => break,
                Some(b'"') => self.quoted()?,
                None | Some(b'\n') => return Err(self.broken()),
                Some(_) => self.at += 1,
            }
        }
        let key = start
            ..start
                + self
                    .source
                    .get(start..self.at)
                    .map_or("", str::trim_end)
                    .len();
        self.at += 1;
        self.skip(|byte| byte == b' ' || byte == b'\t');
        let held = self.value(|byte| byte == b'\n')?;
        let text = self.source.get(held.clone()).map_or("", str::trim_end);
        let value = held.start..held.start + text.len();
        self.line();
        Ok(Entry { key, value })
    }
}

impl Text {
    pub fn read(source: String) -> Result<Self, Malformed> {
        let mut reader = Reader {
            source: &source,
            at: 0,
        };
        if source.starts_with('\u{feff}') {
            reader.at = '\u{feff}'.len_utf8();
        }
        let mut sections = vec![Section::default()];
        loop {
            reader.skip(|byte| byte.is_ascii_whitespace());
            match reader.peek() {
                None => break,
                Some(b';') => reader.line(),
                Some(b'[') => sections.push(reader.header()?),
                Some(_) => {
                    let entry = reader.entry()?;
                    let last = sections.last_mut().ok_or_else(|| reader.broken())?;
                    last.entries.push(entry);
                }
            }
        }
        Ok(Self { source, sections })
    }

    pub fn at(&self, span: &Span) -> &str {
        self.source.get(span.clone()).map_or("", |held| held)
    }

    pub fn tag(&self, section: &Section) -> &str {
        self.at(&section.tag)
    }

    fn among<'e>(&self, entries: &'e [Entry], key: &str) -> Option<&'e Entry> {
        entries.iter().find(|entry| self.at(&entry.key) == key)
    }

    pub fn attribute<'e>(&self, section: &'e Section, key: &str) -> Option<&'e Entry> {
        self.among(&section.attributes, key)
    }

    /// An attribute that is a text.
    pub fn named(&self, section: &Section, key: &str) -> Option<String> {
        unquoted(self.at(&self.attribute(section, key)?.value))
    }

    /// An entry of the lines of a section.
    pub fn value(&self, section: &Section, key: &str) -> Option<&str> {
        self.among(&section.entries, key)
            .map(|entry| self.at(&entry.value))
    }

    /// Where the value of `key` is in the lines of `section`.
    pub fn span(&self, section: &Section, key: &str) -> Option<Span> {
        self.among(&section.entries, key)
            .map(|entry| entry.value.clone())
    }

    /// The section of settings called `tag`.
    pub fn section(&self, tag: &str) -> Option<&Section> {
        self.sections.iter().find(|held| self.tag(held) == tag)
    }

    /// The text with each of `edits` in the place of what is there. They do
    /// not overlap.
    pub fn edited(&self, mut edits: Vec<(Span, String)>) -> String {
        edits.sort_by_key(|(span, _)| span.start);
        let (mut out, mut at) = (String::new(), 0);
        for (span, text) in &edits {
            out.push_str(self.at(&(at..span.start)));
            out.push_str(text);
            at = span.end;
        }
        out.push_str(self.at(&(at..self.source.len())));
        out
    }

    /// Everything `entry` takes of the text, with the end of its last line.
    pub fn whole(&self, entry: &Entry) -> Span {
        let rest = self.source.as_bytes().iter().skip(entry.value.end);
        let end = rest.take_while(|byte| **byte != b'\n').count() + entry.value.end;
        entry.key.start..(end + 1).min(self.source.len())
    }

    /// The line, from one, where `span` starts.
    pub fn line(&self, span: &Span) -> usize {
        let before = self.source.as_bytes().iter().take(span.start);
        before.filter(|byte| **byte == b'\n').count() + 1
    }
}

/// Whether a game or an editor that `has` these features has every tag of `key`.
fn all_tags(key: &str, has: &impl Fn(&str) -> bool) -> bool {
    key.trim().split('.').all(|tag| has(tag.trim()))
}

/// The entry of the `[libraries]` of a descriptor the engine takes for the features it `has`:
/// of those whose tags it all has, the first with the most tags.
pub(crate) fn library<'e>(
    text: &Text,
    section: &'e Section,
    has: impl Fn(&str) -> bool,
) -> Option<&'e Entry> {
    let mut best: Option<(usize, &Entry)> = None;
    for entry in &section.entries {
        let key = text.at(&entry.key);
        let count = key.split('.').count();
        if all_tags(key, &has) && best.is_none_or(|(held, _)| count > held) {
            best = Some((count, entry));
        }
    }
    best.map(|(_, entry)| entry)
}

/// The entry of the `[dependencies]` of a descriptor the engine takes: the first whose tags it
/// all has.
pub(crate) fn dependencies<'e>(
    text: &Text,
    section: &'e Section,
    has: impl Fn(&str) -> bool,
) -> Option<&'e Entry> {
    let mut entries = section.entries.iter();
    entries.find(|entry| all_tags(text.at(&entry.key), &has))
}

/// What a text between quotes says, also one marked as a name or a path.
pub(crate) fn unquoted(value: &str) -> Option<String> {
    let value = value.strip_prefix(['&', '^']).map_or(value, |held| held);
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut letters = inner.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'u' => {
                let digits: String = letters.by_ref().take(4).collect();
                let number = u32::from_str_radix(&digits, 16).ok()?;
                out.push(char::from_u32(number)?);
            }
            other => out.push(other),
        }
    }
    Some(out)
}

/// The texts of a `PackedStringArray`; nothing when `value` is not one that reads whole.
pub(crate) fn listed(value: &str) -> Option<Vec<String>> {
    let inner = called(value, "PackedStringArray").or_else(|| called(value, "PoolStringArray"))?;
    let items = inner.split(',').map(str::trim);
    items
        .filter(|item| !item.is_empty())
        .map(unquoted)
        .collect()
}

/// `text` between quotes, as Godot writes it.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for letter in text.chars() {
        if matches!(letter, '"' | '\\') {
            out.push('\\');
        }
        out.push(letter);
    }
    out.push('"');
    out
}

/// What stands between the parentheses of `name(...)`.
pub(crate) fn called<'v>(value: &'v str, name: &str) -> Option<&'v str> {
    value
        .strip_prefix(name)?
        .trim_start()
        .strip_prefix('(')?
        .strip_suffix(')')
        .map(str::trim)
}
