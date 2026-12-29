//! The input map as the machine interface says it: what `read_settings`
//! answers and `change_settings` takes.

use super::contract::{Refusal, object, text};
use super::params::{Params, wrong};
use builder::{
    Binding, InputAction, InputEvent, Json, Modifiers, joy_axes, joy_buttons, key_code, key_name,
    mouse_buttons,
};

fn number(held: impl ToString) -> Json {
    Json::Number(held.to_string().into_boxed_str())
}

fn name_of(mut held: impl Iterator<Item = (u8, &'static str)>, wanted: u8) -> Json {
    let found = held.find(|(at, _)| *at == wanted);
    found.map_or_else(|| number(wanted), |(_, name)| text(name))
}

fn with_modifiers(mut members: Vec<(&str, Json)>, held: Modifiers) -> Vec<(&str, Json)> {
    members.extend([
        ("ctrl", Json::Bool(held.ctrl)),
        ("alt", Json::Bool(held.alt)),
        ("shift", Json::Bool(held.shift)),
        ("meta", Json::Bool(held.meta)),
    ]);
    members
}

fn event(at: usize, binding: &Binding) -> Json {
    let mut members = match binding.event() {
        Some(InputEvent::Key {
            code,
            physical,
            modifiers,
        }) => with_modifiers(
            Vec::from([
                ("type", text("key")),
                ("key", text(&key_name(code))),
                ("physical", Json::Bool(physical)),
            ]),
            modifiers,
        ),
        Some(InputEvent::Mouse { button, modifiers }) => with_modifiers(
            Vec::from([
                ("type", text("mouse")),
                ("button", name_of(mouse_buttons(), button)),
            ]),
            modifiers,
        ),
        Some(InputEvent::JoyButton { button }) => Vec::from([
            ("type", text("joy_button")),
            ("button", name_of(joy_buttons(), button)),
        ]),
        Some(InputEvent::JoyAxis { axis, positive }) => Vec::from([
            ("type", text("joy_axis")),
            ("axis", name_of(joy_axes(), axis)),
            ("direction", number(if positive { 1 } else { -1 })),
        ]),
        None => Vec::from([("type", text("other")), ("index", number(at))]),
    };
    members.push(("label", text(&binding.label())));
    Json::Object(
        members
            .into_iter()
            .map(|(name, held)| (String::from(name), held))
            .collect(),
    )
}

/// The actions as `read_settings` answers them.
pub(super) fn shown(actions: &[InputAction], most: usize) -> Json {
    let actions = actions.iter().take(most).map(|action| {
        let events = action.events.iter().enumerate();
        let deadzone = if action.editable() {
            number(action.deadzone)
        } else {
            Json::Null
        };
        object([
            ("name", text(&action.name)),
            ("editable", Json::Bool(action.editable())),
            ("deadzone", deadzone),
            (
                "events",
                Json::List(events.map(|(at, held)| event(at, held)).collect()),
            ),
        ])
    });
    Json::List(actions.collect())
}

fn numbered(
    params: &mut Params,
    name: &str,
    held: impl Iterator<Item = (u8, &'static str)>,
) -> Result<u8, Refusal> {
    let wanted = params.text(name)?;
    let mut held = held;
    let found = held.find(|(_, known)| *known == wanted);
    found
        .map(|(at, _)| at)
        .ok_or_else(|| wrong(name, "a name read_settings answers"))
}

fn modifiers(params: &mut Params) -> Result<Modifiers, Refusal> {
    Ok(Modifiers {
        ctrl: params.flag("ctrl")? == Some(true),
        alt: params.flag("alt")? == Some(true),
        shift: params.flag("shift")? == Some(true),
        meta: params.flag("meta")? == Some(true),
    })
}

/// One event of the request: one of `held`, kept as written, or a new one.
fn binding(held: &[Binding], value: Json) -> Result<Binding, Refusal> {
    let mut params = Params::within("events", value)?;
    // What `read_settings` says beside the event is not asked back.
    params.take("label");
    let made = match params.text("type")?.as_str() {
        "key" => {
            let name = params.text("key")?;
            let code = key_code(&name).ok_or_else(|| wrong("key", "the name of a key"))?;
            InputEvent::Key {
                code,
                physical: params.flag("physical")? != Some(false),
                modifiers: modifiers(&mut params)?,
            }
        }
        "mouse" => InputEvent::Mouse {
            button: numbered(&mut params, "button", mouse_buttons())?,
            modifiers: modifiers(&mut params)?,
        },
        "joy_button" => InputEvent::JoyButton {
            button: numbered(&mut params, "button", joy_buttons())?,
        },
        "joy_axis" => InputEvent::JoyAxis {
            axis: numbered(&mut params, "axis", joy_axes())?,
            positive: match params.signed("direction")? {
                Some(1) => true,
                Some(-1) => false,
                _ => return Err(wrong("direction", "1 or -1")),
            },
        },
        "other" => {
            let at: usize = params.number("index")?;
            params.end()?;
            let kept = held.get(at).filter(|held| held.event().is_none());
            return kept
                .cloned()
                .ok_or_else(|| wrong("index", "that of an event of type other"));
        }
        _ => return Err(wrong("type", "key, mouse, joy_button, joy_axis or other")),
    };
    params.end()?;
    let same = held.iter().find(|held| held.event() == Some(made));
    Ok(same.map_or(Binding::New(made), Clone::clone))
}

/// `held` with each change of `asked` made to it.
pub(super) fn changed(held: &[InputAction], asked: Vec<Json>) -> Result<Vec<InputAction>, Refusal> {
    let mut actions = held.to_vec();
    for value in asked {
        let mut params = Params::within("actions", value)?;
        let name = params.text("name")?;
        let at = actions.iter().position(|action| action.name == name);
        if params.flag("remove")? == Some(true) {
            params.end()?;
            let at = at.ok_or_else(|| wrong("name", "an action, to remove it"))?;
            actions.remove(at);
            continue;
        }
        let mut action = at
            .and_then(|at| actions.get(at))
            .map_or_else(|| InputAction::new(&name), Clone::clone);
        if let Some(value) = params.take("deadzone") {
            let read = match &value {
                Json::Number(held) => held.parse::<f64>().ok(),
                _ => None,
            };
            action.deadzone = read.ok_or_else(|| wrong("deadzone", "a number from 0 to 1"))?;
        }
        if let Some(value) = params.take("events") {
            let Json::List(events) = value else {
                return Err(wrong("events", "a list"));
            };
            let before = std::mem::take(&mut action.events);
            for value in events {
                action.events.push(binding(&before, value)?);
            }
        }
        params.end()?;
        match at.and_then(|at| actions.get_mut(at)) {
            Some(place) => *place = action,
            None => actions.push(action),
        }
    }
    Ok(actions)
}

/// Whether writing `actions` takes the engine.
pub(super) fn new_events(actions: &[InputAction]) -> bool {
    let events = actions.iter().flat_map(|action| &action.events);
    events
        .into_iter()
        .any(|held| matches!(held, Binding::New(_)))
}
