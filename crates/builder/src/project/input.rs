//! The input map of the engine settings: the actions of `[input]`, their dead
//! zone and their events. What is not changed stays as it was written, and new
//! events are written by the engine itself.

mod engine;
mod event;
#[cfg(test)]
mod tests;
mod values;

pub use event::{InputEvent, Modifiers, joy_axes, joy_buttons, key_code, key_name, mouse_buttons};

use super::settings::key_of;
use super::text::{Entry, Text, unquoted};
use super::write::{Setting, write_settings};
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const SECTION: &str = "input";
/// The dead zone the engine gives a new action.
pub const DEADZONE: f64 = 0.2;

/// An event of an action: one the file already holds, or one to be written.
#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    /// `event` is `None` for a kind that is only kept.
    Held {
        text: String,
        event: Option<InputEvent>,
    },
    New(InputEvent),
}

impl Binding {
    pub const fn event(&self) -> Option<InputEvent> {
        match self {
            Self::Held { event, .. } => *event,
            Self::New(event) => Some(*event),
        }
    }

    pub fn label(&self) -> String {
        match self.event() {
            Some(event) => event.label(),
            None => String::from("Other event"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InputAction {
    pub name: String,
    pub deadzone: f64,
    pub events: Vec<Binding>,
    /// Members of the dictionary this reader does not know, as written.
    extra: Vec<String>,
    /// The whole value, when it is not one that can be edited.
    opaque: Option<String>,
}

impl InputAction {
    pub fn new(name: &str) -> Self {
        Self {
            name: String::from(name),
            deadzone: DEADZONE,
            events: Vec::new(),
            extra: Vec::new(),
            opaque: None,
        }
    }

    /// Binds `event`, unless it is bound here already.
    pub fn bind(&mut self, event: InputEvent) -> Result<(), String> {
        let new = Binding::New(event);
        if bound(&self.events, &new) {
            return Err([&new.label(), " is already bound to it"].concat());
        }
        self.events.push(new);
        Ok(())
    }

    /// Whether its events and dead zone were read, so they can be changed.
    pub const fn editable(&self) -> bool {
        self.opaque.is_none()
    }

    fn read(name: &str, value: &str) -> Self {
        match Self::members(name, value) {
            Some(action) => action,
            None => Self {
                opaque: Some(String::from(value)),
                ..Self::new(name)
            },
        }
    }

    fn members(name: &str, value: &str) -> Option<Self> {
        let mut action = Self::new(name);
        let (mut deadzone, mut events) = (false, false);
        for member in values::parts(values::inside(value, '{', '}')?) {
            let (key, held) = member.split_once(':')?;
            match unquoted(key.trim())?.as_str() {
                "deadzone" => {
                    action.deadzone = held.trim().parse().ok()?;
                    deadzone = true;
                }
                "events" => {
                    let held = values::parts(values::inside(held, '[', ']')?);
                    action.events = held
                        .into_iter()
                        .map(|text| Binding::Held {
                            text: String::from(text),
                            event: InputEvent::read(text),
                        })
                        .collect();
                    events = true;
                }
                _ => action.extra.push(String::from(member)),
            }
        }
        (deadzone && events).then_some(action)
    }

    /// The value as the engine writes it, with `written` for the new events in
    /// their order.
    fn value(&self, written: &mut impl Iterator<Item = String>) -> io::Result<String> {
        let mut events = Vec::new();
        for binding in &self.events {
            events.push(match binding {
                Binding::Held { text, .. } => text.clone(),
                Binding::New(_) => written
                    .next()
                    .ok_or_else(|| io::Error::other("the engine wrote too few events"))?,
            });
        }
        let mut deadzone = self.deadzone.to_string();
        if !deadzone.contains('.') {
            deadzone.push_str(".0");
        }
        let extra: String = self
            .extra
            .iter()
            .map(|held| [held, ",\n"].concat())
            .collect();
        let events = if events.is_empty() {
            String::from("[]")
        } else {
            ["[", &events.join("\n, "), "\n]"].concat()
        };
        Ok([
            "{\n\"deadzone\": ",
            &deadzone,
            ",\n",
            &extra,
            "\"events\": ",
            &events,
            "\n}",
        ]
        .concat())
    }
}

fn refused(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.into())
}

/// Whether one of `events` is the event of `binding`: an action holds each
/// event once. One that is only kept is compared with none.
fn bound<'a>(events: impl IntoIterator<Item = &'a Binding>, binding: &Binding) -> bool {
    let event = binding.event();
    event.is_some() && events.into_iter().any(|held| held.event() == event)
}

/// The entry of each action the `[input]` sections of `text` declare, with its
/// name, in the order of the file.
pub(super) fn declared(text: &Text) -> Vec<(String, &Entry)> {
    let mut found: Vec<(String, &Entry)> = Vec::new();
    let sections = text.sections.iter();
    let sections = sections.filter(|held| text.tag(held) == SECTION);
    for entry in sections.flat_map(|held| &held.entries) {
        let name = key_of(text, entry);
        // The engine takes the last of two with one name.
        match found.iter_mut().find(|held| held.0 == name) {
            Some(held) => held.1 = entry,
            None => found.push((name, entry)),
        }
    }
    found
}

/// The actions `source`, the text of the engine settings, declares, in the
/// order of the file.
pub fn input_actions(source: &str) -> io::Result<Vec<InputAction>> {
    let text = Text::read(source.to_owned()).map_err(|broken| {
        let why = ["line ", &broken.0.to_string(), " cannot be read"].concat();
        io::Error::new(io::ErrorKind::InvalidData, why)
    })?;
    let actions = declared(&text).into_iter();
    let actions = actions.map(|(name, entry)| InputAction::read(&name, text.at(&entry.value)));
    Ok(actions.collect())
}

/// Why `name` cannot be the name of an action, as the engine's own dialog says.
pub fn action_name(name: &str) -> Result<(), &'static str> {
    let forbidden = |held: char| held.is_control() || "/:=\\\"".contains(held);
    if name.is_empty() || name.trim() != name || name.chars().any(forbidden) {
        return Err(
            "An action name cannot be empty, start or end with a space, or hold / : = \\ \"",
        );
    }
    Ok(())
}

/// What is wrong with an action that is to be written.
fn sound(action: &InputAction, known: bool) -> io::Result<()> {
    if !action.editable() {
        let why = ["The action ", &action.name, " cannot be edited here"].concat();
        return Err(refused(why));
    }
    if !known {
        action_name(&action.name).map_err(refused)?;
    }
    if !(0.0..=1.0).contains(&action.deadzone) {
        return Err(refused("A dead zone is a number from 0 to 1"));
    }
    let mut events = action.events.iter().enumerate();
    let twice = events.find(|(at, held)| bound(action.events.iter().take(*at), held));
    if let Some((_, held)) = twice {
        let why = [
            &held.label(),
            " is already bound to the action ",
            &action.name,
        ]
        .concat();
        return Err(refused(why));
    }
    Ok(())
}

/// What the engine is needed for and where it works.
pub struct Writer<'a> {
    /// The Godot executable, which only new events need.
    pub engine: Option<&'a Path>,
    /// A folder this program owns, for the temporary project.
    pub scratch: &'a Path,
    pub cancel: &'a AtomicBool,
}

/// `source` with its input map made into `actions`: the ones not listed are
/// removed, the ones that differ are rewritten and every other byte stays.
/// What is refused is `InvalidInput`.
pub fn with_input(source: &str, actions: &[InputAction], writer: &Writer) -> io::Result<String> {
    let before = input_actions(source)?;
    let mut changed: Vec<&InputAction> = Vec::new();
    for (at, action) in actions.iter().enumerate() {
        if actions.iter().take(at).any(|held| held.name == action.name) {
            let why = ["There is more than one action called ", &action.name].concat();
            return Err(refused(why));
        }
        let known = before.iter().find(|held| held.name == action.name);
        if known != Some(action) {
            sound(action, known.is_some())?;
            changed.push(action);
        }
    }
    let new: Vec<InputEvent> = changed
        .iter()
        .flat_map(|action| &action.events)
        .filter_map(|binding| match binding {
            Binding::New(event) => Some(*event),
            Binding::Held { .. } => None,
        })
        .collect();
    let written = if new.is_empty() {
        Vec::new()
    } else {
        let why = "Set the Godot engine first: it writes the new input events";
        let engine = writer.engine.ok_or_else(|| refused(why))?;
        engine::serialize(engine, writer.scratch, &new, writer.cancel)?
    };
    let mut written = written.into_iter();
    let mut values = Vec::new();
    for action in changed {
        values.push((action.name.as_str(), Some(action.value(&mut written)?)));
    }
    let gone = before
        .iter()
        .filter(|held| !actions.iter().any(|action| action.name == held.name));
    values.extend(gone.map(|held| (held.name.as_str(), None)));
    let settings: Vec<Setting> = values
        .iter()
        .map(|(key, value)| Setting {
            section: SECTION,
            key,
            value: value.as_deref(),
        })
        .collect();
    write_settings(source, &settings)
}
