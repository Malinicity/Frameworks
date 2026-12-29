//! The events an input action is bound to: what the editor can make and name,
//! and what it reads of one the engine already wrote.

use super::super::text::{called, unquoted};
use super::values::parts;

/// The modifier keys held with a key or a mouse button.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

/// One event of an action, for any device.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputEvent {
    /// `code` is the engine's `Key`; a physical one names the place on the
    /// keyboard, whatever the layout writes there.
    Key {
        code: u32,
        physical: bool,
        modifiers: Modifiers,
    },
    Mouse {
        button: u8,
        modifiers: Modifiers,
    },
    JoyButton {
        button: u8,
    },
    JoyAxis {
        axis: u8,
        positive: bool,
    },
}

const SPECIAL: u32 = 1 << 22;

/// The names of the keys that are not a letter or a digit.
const KEYS: &[(u32, &str)] = &[
    (SPECIAL + 1, "Escape"),
    (SPECIAL + 2, "Tab"),
    (SPECIAL + 4, "Backspace"),
    (SPECIAL + 5, "Enter"),
    (SPECIAL + 6, "KpEnter"),
    (SPECIAL + 7, "Insert"),
    (SPECIAL + 8, "Delete"),
    (SPECIAL + 9, "Pause"),
    (SPECIAL + 10, "Print"),
    (SPECIAL + 13, "Home"),
    (SPECIAL + 14, "End"),
    (SPECIAL + 15, "Left"),
    (SPECIAL + 16, "Up"),
    (SPECIAL + 17, "Right"),
    (SPECIAL + 18, "Down"),
    (SPECIAL + 19, "PageUp"),
    (SPECIAL + 20, "PageDown"),
    (SPECIAL + 21, "Shift"),
    (SPECIAL + 22, "Ctrl"),
    (SPECIAL + 23, "Meta"),
    (SPECIAL + 24, "Alt"),
    (SPECIAL + 25, "CapsLock"),
    (SPECIAL + 26, "NumLock"),
    (SPECIAL + 27, "ScrollLock"),
    (SPECIAL + 66, "Menu"),
    (SPECIAL + 129, "KpMultiply"),
    (SPECIAL + 130, "KpDivide"),
    (SPECIAL + 131, "KpSubtract"),
    (SPECIAL + 132, "KpPeriod"),
    (SPECIAL + 133, "KpAdd"),
    (32, "Space"),
    (39, "Apostrophe"),
    (44, "Comma"),
    (45, "Minus"),
    (46, "Period"),
    (47, "Slash"),
    (59, "Semicolon"),
    (61, "Equal"),
    (91, "BracketLeft"),
    (92, "Backslash"),
    (93, "BracketRight"),
    (96, "Backquote"),
];
/// `F1` is the first of thirty five that follow each other.
const F1: u32 = SPECIAL + 28;
const FUNCTIONS: u32 = 35;
const KEYPAD: u32 = SPECIAL + 134;

const MOUSE: &[&str] = &[
    "Left",
    "Right",
    "Middle",
    "WheelUp",
    "WheelDown",
    "WheelLeft",
    "WheelRight",
    "XButton1",
    "XButton2",
];
const BUTTONS: &[&str] = &[
    "A",
    "B",
    "X",
    "Y",
    "Back",
    "Guide",
    "Start",
    "LeftStick",
    "RightStick",
    "LeftShoulder",
    "RightShoulder",
    "DpadUp",
    "DpadDown",
    "DpadLeft",
    "DpadRight",
    "Misc1",
    "Paddle1",
    "Paddle2",
    "Paddle3",
    "Paddle4",
    "Touchpad",
];
const AXES: &[&str] = &[
    "LeftX",
    "LeftY",
    "RightX",
    "RightY",
    "LeftTrigger",
    "RightTrigger",
];

/// What the key `code` is called; a code without a name is `#` and its number.
pub fn key_name(code: u32) -> String {
    if let Some((_, name)) = KEYS.iter().find(|(held, _)| *held == code) {
        return String::from(*name);
    }
    if (F1..F1 + FUNCTIONS).contains(&code) {
        return ["F", &(code - F1 + 1).to_string()].concat();
    }
    if (KEYPAD..KEYPAD + 10).contains(&code) {
        return ["Kp", &(code - KEYPAD).to_string()].concat();
    }
    match char::from_u32(code) {
        Some(held) if held.is_ascii_uppercase() || held.is_ascii_digit() => String::from(held),
        _ => ["#", &code.to_string()].concat(),
    }
}

/// The key `name` calls, as [`key_name`] writes it.
pub fn key_code(name: &str) -> Option<u32> {
    if let Some((code, _)) = KEYS.iter().find(|(_, held)| *held == name) {
        return Some(*code);
    }
    let numbered = |prefix: &str| name.strip_prefix(prefix)?.parse::<u32>().ok();
    if let Some(number) = numbered("F").filter(|held| (1..=FUNCTIONS).contains(held)) {
        return Some(F1 + number - 1);
    }
    if let Some(number) = numbered("Kp").filter(|held| *held < 10) {
        return Some(KEYPAD + number);
    }
    if let Some(number) = numbered("#").filter(|held| *held > 0) {
        return Some(number);
    }
    let mut letters = name.chars();
    let only = letters.next().filter(|_| letters.next().is_none())?;
    (only.is_ascii_uppercase() || only.is_ascii_digit()).then_some(u32::from(only))
}

/// The names of the mouse buttons with their numbers.
pub fn mouse_buttons() -> impl Iterator<Item = (u8, &'static str)> {
    (1..).zip(MOUSE.iter().copied())
}

/// The names of the gamepad buttons with their numbers.
pub fn joy_buttons() -> impl Iterator<Item = (u8, &'static str)> {
    (0..).zip(BUTTONS.iter().copied())
}

/// The names of the gamepad axes with their numbers.
pub fn joy_axes() -> impl Iterator<Item = (u8, &'static str)> {
    (0..).zip(AXES.iter().copied())
}

fn named(mut held: impl Iterator<Item = (u8, &'static str)>, number: u8) -> String {
    let found = held.find(|(at, _)| *at == number);
    found.map_or_else(
        || ["#", &number.to_string()].concat(),
        |(_, name)| String::from(name),
    )
}

impl InputEvent {
    /// What the event is, in one line.
    pub fn label(self) -> String {
        let held = |modifiers: Modifiers| {
            let names = [
                (modifiers.ctrl, "Ctrl+"),
                (modifiers.alt, "Alt+"),
                (modifiers.shift, "Shift+"),
                (modifiers.meta, "Meta+"),
            ];
            let on = names.into_iter().filter(|(on, _)| *on);
            on.map(|(_, name)| name).collect::<String>()
        };
        match self {
            Self::Key {
                code,
                physical,
                modifiers,
            } => {
                let place = if physical { " (physical)" } else { "" };
                [&held(modifiers), &key_name(code), place].concat()
            }
            Self::Mouse { button, modifiers } => {
                let name = named(mouse_buttons(), button);
                [&held(modifiers), "Mouse ", &name].concat()
            }
            Self::JoyButton { button } => ["Gamepad ", &named(joy_buttons(), button)].concat(),
            Self::JoyAxis { axis, positive } => {
                let sign = if positive { " +" } else { " -" };
                ["Gamepad ", &named(joy_axes(), axis), sign].concat()
            }
        }
    }

    /// The event `text` writes, when it is one of those above.
    pub(super) fn read(text: &str) -> Option<Self> {
        let mut held = parts(called(text, "Object")?);
        let mut held = held.drain(..);
        let class = held.next()?;
        let fields: Vec<(String, &str)> = held
            .filter_map(|field| {
                let (key, value) = field.split_once(':')?;
                Some((unquoted(key.trim())?, value.trim()))
            })
            .collect();
        let said = |key: &str| fields.iter().find(|(held, _)| held == key).map(|(_, v)| *v);
        let number = |key: &str| said(key).and_then(|held| held.parse::<u32>().ok());
        let flag = |key: &str| said(key) == Some("true");
        let small = |key: &str| said(key).and_then(|held| held.parse::<u8>().ok());
        let modifiers = Modifiers {
            ctrl: flag("ctrl_pressed"),
            alt: flag("alt_pressed"),
            shift: flag("shift_pressed"),
            meta: flag("meta_pressed"),
        };
        match class {
            "InputEventKey" => {
                let physical = number("keycode").is_none_or(|held| held == 0);
                let code = number(if physical {
                    "physical_keycode"
                } else {
                    "keycode"
                })?;
                (code != 0).then_some(Self::Key {
                    code,
                    physical,
                    modifiers,
                })
            }
            "InputEventMouseButton" => Some(Self::Mouse {
                button: small("button_index")?,
                modifiers,
            }),
            "InputEventJoypadButton" => Some(Self::JoyButton {
                button: small("button_index")?,
            }),
            "InputEventJoypadMotion" => {
                let value: f64 = said("axis_value")?.parse().ok()?;
                Some(Self::JoyAxis {
                    axis: small("axis")?,
                    positive: value >= 0.0,
                })
            }
            _ => None,
        }
    }

    /// The event as one line of the request the engine serializes.
    pub(super) fn asked(self) -> String {
        let bits = |held: Modifiers| {
            let on = [held.ctrl, held.alt, held.shift, held.meta];
            on.map(|held| if held { '1' } else { '0' })
                .iter()
                .collect::<String>()
        };
        match self {
            Self::Key {
                code,
                physical,
                modifiers,
            } => {
                let physical = if physical { "1" } else { "0" };
                ["key", &code.to_string(), physical, &bits(modifiers)].join("\t")
            }
            Self::Mouse { button, modifiers } => {
                ["mouse", &button.to_string(), &bits(modifiers)].join("\t")
            }
            Self::JoyButton { button } => ["button", &button.to_string()].join("\t"),
            Self::JoyAxis { axis, positive } => {
                let value = if positive { "1" } else { "-1" };
                ["axis", &axis.to_string(), value].join("\t")
            }
        }
    }
}
