//! The small words a dialogue is written with: names, text segments, links and checks.

use crate::emit::quoted;
use visual::semantic::{Act, Check, Then};

pub(crate) fn upper(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

pub(super) fn camel(name: &str) -> String {
    let mut out = String::new();
    for word in name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut chars = word.chars();
        out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(chars.as_str());
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'D');
    }
    out
}

/// A line of text as segments. `{0}` is what the player typed into variable 0 and `{#0}` the
/// first number the game keeps for good; `{pause 0.5}` waits that many seconds, `{speed 30}`
/// sets the characters per second from there on, `{effect 2}` and `{glossary 5}` name an effect
/// or an entry by the game's number. Anything else between braces stays as written.
pub(super) fn segments(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let (before, here) = rest.split_at(open);
        plain.push_str(before);
        let marked = here.find('}').and_then(|close| {
            let body = here.get(1..close)?;
            Some((marker(body)?, here.get(close + 1..)?))
        });
        if let Some((segment, tail)) = marked {
            flush(&mut parts, &mut plain);
            parts.push(segment);
            rest = tail;
        } else {
            plain.push('{');
            rest = here.split_at(1).1;
        }
    }
    plain.push_str(rest);
    if !plain.is_empty() || parts.is_empty() {
        flush(&mut parts, &mut plain);
    }
    parts
}

fn flush(parts: &mut Vec<String>, plain: &mut String) {
    if !plain.is_empty() || parts.is_empty() {
        parts.push(["Segment::Plain(", &quoted(plain), ")"].concat());
        plain.clear();
    }
}

fn digit(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let found = chars.next().filter(char::is_ascii_digit)?;
    chars.next().is_none().then_some(found)
}

fn variable(scope: &str, digit: char) -> String {
    [
        "Segment::Variable(VarId::",
        scope,
        "(",
        &digit.to_string(),
        "))",
    ]
    .concat()
}

/// The segment a word between braces stands for, when it stands for one.
fn marker(body: &str) -> Option<String> {
    if let Some(kept) = body.strip_prefix('#') {
        return digit(kept).map(|found| variable("Persistent", found));
    }
    if let Some(found) = digit(body) {
        return Some(variable("Session", found));
    }
    let (word, value) = body.split_once(' ')?;
    let value = value.trim();
    match word {
        "pause" | "speed" => {
            let seconds: f32 = value.parse().ok()?;
            if !seconds.is_finite() || seconds < 0.0 {
                return None;
            }
            let kind = if word == "pause" { "Pause" } else { "Speed" };
            Some(["Segment::", kind, "(", &seconds.to_string(), "_f32)"].concat())
        }
        "effect" | "glossary" => {
            let number: u16 = value.parse().ok()?;
            let kind = if word == "effect" {
                "Effect"
            } else {
                "Glossary"
            };
            Some(["Segment::", kind, "(", &number.to_string(), ")"].concat())
        }
        _ => None,
    }
}

pub(super) fn state(then: Then, beats: usize) -> String {
    match then {
        Then::Beat(at) => (2 * at as usize).to_string(),
        Then::End => (2 * beats).to_string(),
    }
}

/// The condition as Rust that asks `reader`.
pub(crate) fn read(reader: &str, check: Check) -> String {
    match check {
        Check::Always => String::from("true"),
        Check::Item { key, at_least } => [
            reader,
            ".item_count(",
            &key.to_string(),
            ") >= ",
            &at_least.to_string(),
        ]
        .concat(),
        Check::Quest { key, state } => [
            reader,
            ".quest_state(",
            &key.to_string(),
            ") == ",
            &state.to_string(),
        ]
        .concat(),
        Check::Tag { key } => [reader, ".has_tag(", &key.to_string(), ")"].concat(),
        // A number of the conversation is read from its session, not from the game.
        Check::Number { key, at_least } => [
            "matches!(cx.session.get(cx.memory, VarId::Session(",
            &key.to_string(),
            ")), Ok(Value::Int(held)) if held >= ",
            &at_least.to_string(),
            ")",
        ]
        .concat(),
        Check::Attribute { key, at_least } => [
            reader,
            ".attribute(",
            &key.to_string(),
            ") >= ",
            &at_least.to_string(),
            ".0",
        ]
        .concat(),
    }
}

pub(crate) fn action(act: Act) -> String {
    let (key, count) = (act.key().to_string(), act.count().map(|n| n.to_string()));
    if let (Act::Trade { .. }, Some(count), Some((give, units))) = (act, &count, act.handed()) {
        return [
            "Action::Trade { key: ",
            &key,
            ", count: ",
            count,
            ", give: ",
            &give.to_string(),
            ", units: ",
            &units.to_string(),
            " }",
        ]
        .concat();
    }
    let word = match act {
        Act::SendEvent(_) => "SendEvent",
        Act::AddTag(_) => "AddTag",
        Act::RemoveTag(_) => "RemoveTag",
        Act::StartQuest(_) => "StartQuest",
        Act::QuestEvent(_) => "QuestEvent",
        Act::PlayCue(_) => "PlayCue",
        Act::ActivateAbility(_) => "ActivateAbility",
        Act::Count(_) => "Count",
        Act::SetNumber { .. } => "SetNumber",
        Act::AddNumber { .. } => "AddNumber",
        Act::GiveItem { .. } => "GiveItem",
        Act::TakeItem { .. } => "TakeItem",
        Act::Trade { .. } => "Trade",
    };
    match count {
        Some(count) => [
            "Action::",
            word,
            " { key: ",
            &key,
            ", count: ",
            &count,
            " }",
        ]
        .concat(),
        None => ["Action::", word, "(", &key, ")"].concat(),
    }
}

pub(super) fn hex(value: u64) -> String {
    let mut out = String::new();
    for shift in (0..16).rev() {
        let digit = ((value >> (shift * 4)) & 0xf) as u32;
        out.extend(char::from_digit(digit, 16));
    }
    out
}
