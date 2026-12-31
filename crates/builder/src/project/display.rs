//! The window and stretch settings `project.godot` keeps under `[display]`, by the engine's own
//! keys, each with the values the engine takes.

use super::text::{quoted, unquoted};
use super::write::{Setting, setting, write_settings};
use crate::Json;
use std::io;

const SECTION: &str = "display";

/// What a setting holds.
#[derive(Clone, Copy)]
enum Held {
    Flag,
    /// A whole number in this range.
    Whole(u32, u32),
    /// A number above zero.
    Scale,
    /// One of these texts.
    Word(&'static [&'static str]),
}

const DISPLAY: [(&str, Held); 12] = [
    ("window/size/viewport_width", Held::Whole(1, 16384)),
    ("window/size/viewport_height", Held::Whole(1, 16384)),
    ("window/size/window_width_override", Held::Whole(0, 16384)),
    ("window/size/window_height_override", Held::Whole(0, 16384)),
    ("window/size/mode", Held::Whole(0, 4)),
    ("window/size/resizable", Held::Flag),
    (
        "window/stretch/mode",
        Held::Word(&["disabled", "canvas_items", "viewport"]),
    ),
    (
        "window/stretch/aspect",
        Held::Word(&["ignore", "keep", "keep_width", "keep_height", "expand"]),
    ),
    ("window/stretch/scale", Held::Scale),
    (
        "window/stretch/scale_mode",
        Held::Word(&["fractional", "integer"]),
    ),
    ("window/handheld/orientation", Held::Whole(0, 6)),
    ("window/vsync/vsync_mode", Held::Whole(0, 3)),
];

/// The display settings the file writes, by key. One it does not write is the engine's default.
pub fn display_settings(settings: &str) -> Vec<(String, Json)> {
    let held = DISPLAY.iter().filter_map(|(key, kind)| {
        let value = setting(settings, SECTION, key)?.trim();
        let value = match kind {
            Held::Flag => Json::Bool(value == "true"),
            Held::Word(_) => Json::Text(unquoted(value)?),
            Held::Whole(..) | Held::Scale if value.parse::<f64>().is_ok() => {
                Json::Number(value.into())
            }
            Held::Whole(..) | Held::Scale => Json::Text(value.to_owned()),
        };
        Some(((*key).to_owned(), value))
    });
    held.collect()
}

/// `value` as the file writes it, when the setting takes it.
fn written(kind: Held, value: &Json) -> Option<String> {
    match (kind, value) {
        (Held::Flag, Json::Bool(held)) => Some(held.to_string()),
        (Held::Whole(low, high), Json::Number(held)) => {
            let held: u32 = held.parse().ok()?;
            (low..=high).contains(&held).then(|| held.to_string())
        }
        (Held::Scale, Json::Number(held)) => {
            let held: f64 = held.parse().ok()?;
            // The engine writes a float with its point.
            let text = held.to_string();
            let point = if text.contains('.') { "" } else { ".0" };
            (held.is_finite() && held > 0.0).then(|| [text.as_str(), point].concat())
        }
        (Held::Word(words), Json::Text(held)) => {
            words.contains(&held.as_str()).then(|| quoted(held))
        }
        _ => None,
    }
}

/// What a setting takes, to say in a refusal.
fn takes(kind: Held) -> String {
    match kind {
        Held::Flag => String::from("true or false"),
        Held::Whole(low, high) => {
            let (low, high) = (low.to_string(), high.to_string());
            ["a whole number from ", &low, " to ", &high].concat()
        }
        Held::Scale => String::from("a number above zero"),
        Held::Word(words) => words.join(", "),
    }
}

/// `settings` with each display setting of `changes` as asked; null leaves it to the engine.
pub fn with_display(settings: &str, changes: &[(String, Json)]) -> io::Result<String> {
    let refused = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
    let mut held = Vec::new();
    for (asked, value) in changes {
        let found = DISPLAY.iter().find(|(key, _)| key == asked);
        let Some((key, kind)) = found else {
            let keys: Vec<&str> = DISPLAY.iter().map(|(key, _)| *key).collect();
            let why = [asked, " is not a display setting: ", &keys.join(", ")].concat();
            return Err(refused(why));
        };
        let value = match value {
            Json::Null => None,
            value => Some(
                written(*kind, value)
                    .ok_or_else(|| refused([key, " takes ", &takes(*kind)].concat()))?,
            ),
        };
        held.push((*key, value));
    }
    let asked: Vec<Setting<'_>> = held
        .iter()
        .map(|(key, value)| Setting {
            section: SECTION,
            key,
            value: value.as_deref(),
        })
        .collect();
    write_settings(settings, &asked)
}
