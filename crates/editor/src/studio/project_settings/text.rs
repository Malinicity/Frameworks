//! The keys of `[application]` in the text of `project.godot`, found and
//! written by line, so that every other line stays as it is.

use std::ops::Range;

pub(super) const NAME: &str = "config/name";
pub(super) const MAIN_SCENE: &str = "run/main_scene";
const SECTION: &str = "[application]";

/// `text` between quotes, as the engine's format escapes it.
pub(in crate::studio) fn quoted(text: &str) -> String {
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

/// Whether a string is still open at the end of `line`, having started `open`.
fn open_after(line: &str, mut open: bool) -> bool {
    let mut escaped = false;
    for letter in line.chars() {
        if escaped {
            escaped = false;
        } else if open && letter == '\\' {
            escaped = true;
        } else if letter == '"' {
            open = !open;
        }
    }
    open
}

/// Each line with those a string of it runs on to, and where it starts.
fn statements(settings: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut lines = settings.split_inclusive('\n');
    let mut start = 0;
    std::iter::from_fn(move || {
        let first = lines.next()?;
        let mut length = first.len();
        let mut open = !first.trim_start().starts_with(';') && open_after(first, false);
        while open && let Some(next) = lines.next() {
            length += next.len();
            open = open_after(next, true);
        }
        let at = start;
        start += length;
        let held = settings.get(at..start).map_or("", |held| held);
        Some((at, held))
    })
}

fn bare(statement: &str) -> &str {
    statement.trim_start_matches('\u{feff}').trim()
}

/// Where the entry `key` of `[application]` is, and its value.
fn entry<'t>(settings: &'t str, key: &str) -> Option<(Range<usize>, &'t str)> {
    let mut application = false;
    for (at, statement) in statements(settings) {
        let line = bare(statement);
        if line.starts_with('[') {
            application = line == SECTION;
        } else if application
            && let Some(value) = line.strip_prefix(key)
            && let Some(value) = value.strip_prefix('=')
        {
            return Some((at..at + statement.len(), value));
        }
    }
    None
}

/// The scene `[application]` names as the main one, by path or unique id.
pub(in crate::studio) fn main_scene(settings: &str) -> Option<&str> {
    let (_, value) = entry(settings, MAIN_SCENE)?;
    let scene = value.strip_prefix('"')?.strip_suffix('"')?;
    let named = |scheme| {
        let rest = scene.strip_prefix(scheme);
        rest.is_some_and(|rest: &str| !rest.is_empty())
    };
    ["res://", "uid://"].into_iter().any(named).then_some(scene)
}

/// Where a new entry of `[application]` goes: under its header.
fn under_header(settings: &str) -> Option<usize> {
    let mut rest = statements(settings).skip_while(|(_, held)| bare(held) != SECTION);
    let (at, header) = rest.next()?;
    let blank = rest.take_while(|(_, held)| bare(held).is_empty());
    Some(at + header.len() + blank.map(|(_, held)| held.len()).sum::<usize>())
}

/// `settings` with `key` of `[application]` written as `value`, or without it.
pub(super) fn with_entry(settings: &str, key: &str, value: Option<&str>) -> String {
    let end = if settings.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let part = |range: Range<usize>| settings.get(range).map_or("", |held| held);
    let line = value.map(|value| [key, "=", value].concat());
    if let Some((span, _)) = entry(settings, key) {
        let old = part(span.clone());
        let ending = part(span.start + old.trim_end_matches(['\r', '\n']).len()..span.end);
        let new = line.map_or_else(String::new, |line| [&line, ending].concat());
        return [part(0..span.start), &new, part(span.end..settings.len())].concat();
    }
    let Some(line) = line else {
        return String::from(settings);
    };
    let broken = |before: &str| {
        if before.is_empty() || before.ends_with('\n') {
            ""
        } else {
            end
        }
    };
    match under_header(settings) {
        Some(at) => {
            let (before, after) = (part(0..at), part(at..settings.len()));
            [before, broken(before), &line, end, after].concat()
        }
        None => [
            settings,
            broken(settings),
            end,
            SECTION,
            end,
            end,
            &line,
            end,
        ]
        .concat(),
    }
}
