//! The small words a dialogue is written with: names, text segments, links and checks.

use crate::emit::quoted;
use visual::semantic::{Act, Check, Dialogue, LineMark, Then};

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
/// or an entry by the game's number, and `{key smith.hello}` is the name the line is translated
/// by. Anything else between braces stays as written. The document says what a mark is.
pub(super) fn segments(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut name = None;
    for (words, mark) in Dialogue::marked(text) {
        plain.push_str(&words);
        match mark {
            Some(LineMark::Key(key)) => name = Some(key),
            Some(mark) => {
                flush(&mut parts, &mut plain);
                parts.push(segment(mark));
            }
            None => {}
        }
    }
    if !plain.is_empty() || parts.is_empty() {
        flush(&mut parts, &mut plain);
    }
    // A name comes first, so that the line is found without reading it whole.
    if let Some(name) = name {
        parts.insert(0, segment(LineMark::Key(name)));
    }
    parts
}

fn flush(parts: &mut Vec<String>, plain: &mut String) {
    if !plain.is_empty() || parts.is_empty() {
        parts.push(["Segment::Plain(", &quoted(plain), ")"].concat());
        plain.clear();
    }
}

/// The segment of a mark, as it is written in the game.
fn segment(mark: LineMark<'_>) -> String {
    let variable =
        |scope, value: &str| ["Segment::Variable(VarId::", scope, "(", value, "))"].concat();
    let number = |held, value: &str| ["Segment::", held, "(", value, ")"].concat();
    let seconds = |held, value: f32| ["Segment::", held, "(", &value.to_string(), "_f32)"].concat();
    match mark {
        LineMark::Key(name) => ["Segment::Key(", &quoted(name), ")"].concat(),
        LineMark::Session(held) => variable("Session", &held.to_string()),
        LineMark::Kept(held) => variable("Persistent", &held.to_string()),
        LineMark::Pause(held) => seconds("Pause", held),
        LineMark::Speed(held) => seconds("Speed", held),
        LineMark::Effect(held) => number("Effect", &held.to_string()),
        LineMark::Glossary(held) => number("Glossary", &held.to_string()),
    }
}

pub(super) fn state(then: Then, beats: usize) -> String {
    match then {
        Then::Beat(at) => (2 * at as usize).to_string(),
        Then::End => (2 * beats).to_string(),
    }
}

/// Whether the conditions ask nothing, so that they always hold.
pub(super) fn open(checks: &[Check]) -> bool {
    checks.iter().all(|check| *check == Check::Always)
}

/// Every condition of a list as one Rust expression that stops at the first that fails.
/// A condition written twice is asked once.
pub(super) fn all(reader: &str, checks: &[Check]) -> String {
    let asked: Vec<String> = checks
        .iter()
        .enumerate()
        .filter(|(at, check)| {
            let before = checks.iter().take(*at);
            **check != Check::Always && !before.into_iter().any(|held| held == *check)
        })
        .map(|(_, check)| read(reader, check))
        .collect();
    if asked.is_empty() {
        String::from("true")
    } else {
        asked.join(" && ")
    }
}

/// The condition as Rust that asks `reader`.
pub(crate) fn read(reader: &str, check: &Check) -> String {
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
        Check::Quest {
            key,
            state: Check::READY,
        } => [reader, ".quest_ready(", &key.to_string(), ")"].concat(),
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

pub(crate) fn action(act: &Act) -> String {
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
