//! Writing entries of the engine settings (`project.godot`) in any section, with
//! values that may run over several lines. What is not asked for stays byte by
//! byte as it was.

use super::settings::key_of;
use super::text::{Section, Span, Text, quoted};
use std::io;

/// One entry to write or remove.
#[derive(Clone, Copy, Debug)]
pub struct Setting<'a> {
    /// The header without brackets, such as `application`; empty for the lines
    /// before the first header.
    pub section: &'a str,
    /// The name as the engine knows it, not yet quoted.
    pub key: &'a str,
    /// The text of one value as the engine writes it, lines separated by `\n`.
    /// `None` removes the entry.
    pub value: Option<&'a str>,
}

fn refused(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

fn read(source: &str) -> io::Result<Text> {
    Text::read(source.to_owned()).map_err(|broken| {
        let why = ["line ", &broken.0.to_string(), " cannot be read"].concat();
        io::Error::new(io::ErrorKind::InvalidData, why)
    })
}

/// The key as it stands before the `=`, quoted when the engine would.
fn encoded(key: &str) -> String {
    let plain = |held: char| ('!'..='~').contains(&held) && !"=\";[]".contains(held);
    if key.chars().all(plain) {
        String::from(key)
    } else {
        quoted(key)
    }
}

/// Whether `value` is one whole value, so that writing it cannot break the file.
fn one_value(value: &str) -> bool {
    let line = ["k=", value, "\n"].concat();
    let Ok(text) = Text::read(line) else {
        return false;
    };
    let [only] = text.sections.as_slice() else {
        return false;
    };
    let [entry] = only.entries.as_slice() else {
        return false;
    };
    !value.is_empty() && text.at(&entry.value) == value
}

/// `value` with the line ends of the file, leaving those inside texts.
fn ended(value: &str, end: &str) -> String {
    if end == "\n" {
        return String::from(value);
    }
    let (mut out, mut open, mut escaped) = (String::new(), false, false);
    for letter in value.chars() {
        match letter {
            _ if escaped => escaped = false,
            '\\' if open => escaped = true,
            '"' => open = !open,
            // A value kept from the file has its line ends already.
            '\r' if !open => continue,
            '\n' if !open => {
                out.push_str(end);
                continue;
            }
            _ => {}
        }
        out.push(letter);
    }
    out
}

/// The entries of `key`, in the order of the file.
fn matches(text: &Text, section: &str, key: &str) -> Vec<(Span, Span)> {
    let sections = text
        .sections
        .iter()
        .filter(|held| text.tag(held) == section);
    let entries = sections.flat_map(|held| &held.entries);
    let named = entries.filter(|entry| key_of(text, entry) == key);
    named
        .map(|entry| (text.whole(entry), entry.value.clone()))
        .collect()
}

/// Past the line that starts at or before `at`.
fn after_line(source: &str, at: usize) -> usize {
    let rest = source.get(at..).map_or("", |held| held);
    rest.find('\n').map_or(source.len(), |end| at + end + 1)
}

/// Where a new entry of the section goes: after its last one, else under its
/// header and the blank lines that follow.
fn place(text: &Text, section: &Section) -> usize {
    if let Some(last) = section.entries.last() {
        return text.whole(last).end;
    }
    if section.tag.is_empty() {
        // Before the first header, which starts one byte ahead of its tag.
        let first = text.sections.get(1);
        return first.map_or(text.source.len(), |held| held.tag.start.saturating_sub(1));
    }
    let mut at = after_line(&text.source, section.tag.end);
    while let Some(rest) = text.source.get(at..).filter(|rest| !rest.is_empty()) {
        let next = after_line(&text.source, at);
        let line = rest.get(..next - at).map_or("", str::trim);
        if !line.is_empty() {
            break;
        }
        at = next;
    }
    at
}

fn one(source: &str, setting: Setting<'_>, end: &str) -> io::Result<String> {
    let text = read(source)?;
    let found = matches(&text, setting.section, setting.key);
    let Some(value) = setting.value else {
        let removed = found.into_iter().map(|(whole, _)| (whole, String::new()));
        return Ok(text.edited(removed.collect()));
    };
    let value = ended(value, end);
    // The last one is what the engine takes.
    if let Some((_, span)) = found.into_iter().next_back() {
        return Ok(text.edited(Vec::from([(span, value)])));
    }
    let line = [&encoded(setting.key), "=", &value, end].concat();
    let broken = |before: &str| {
        if before.is_empty() || before.ends_with('\n') {
            ""
        } else {
            end
        }
    };
    let mut sections = text.sections.iter();
    if let Some(section) = sections.rfind(|held| text.tag(held) == setting.section) {
        let at = place(&text, section);
        let (before, after) = (text.at(&(0..at)), text.at(&(at..text.source.len())));
        return Ok([before, broken(before), &line, after].concat());
    }
    let header = ["[", setting.section, "]"].concat();
    Ok([
        source,
        broken(source),
        end,
        &header,
        end,
        end,
        line.as_str(),
    ]
    .concat())
}

fn sound(setting: &Setting<'_>) -> io::Result<()> {
    let tag = |held: char| !held.is_whitespace() && !matches!(held, '[' | ']' | '=' | ';');
    if !setting.section.chars().all(tag) {
        return Err(refused("that is not the name of a section"));
    }
    if setting.key.is_empty() || setting.key.chars().any(char::is_control) {
        return Err(refused("that is not the name of a setting"));
    }
    if setting.value.is_some_and(|value| !one_value(value)) {
        return Err(refused("that is not one whole value"));
    }
    Ok(())
}

/// `source` with each of `settings` written in its section, or removed. A file
/// that cannot be read whole, and a value that is not one, are refused.
pub fn write_settings(source: &str, settings: &[Setting<'_>]) -> io::Result<String> {
    let end = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut made = String::from(source);
    for setting in settings {
        sound(setting)?;
        made = one(&made, *setting, end)?;
    }
    read(&made)?;
    Ok(made)
}

/// The text of the value `source` holds for `key` of `section`; `None` also for
/// a file that cannot be read.
pub fn setting<'a>(source: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let text = read(source).ok()?;
    let (_, value) = matches(&text, section, key).pop()?;
    source.get(value)
}

#[cfg(test)]
mod tests;
