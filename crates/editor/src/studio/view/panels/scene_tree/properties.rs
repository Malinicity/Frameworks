//! The properties of the chosen node: what each holds and inherits, giving one a value and
//! taking an override back.

use super::words::valued;
use super::{choices, heading, muted, say};
use crate::access::button;
use crate::studio::Message;
use crate::studio::resource_tools::compose::{Change, Msg, Stage, State};
use crate::studio::view::action;
use crate::theme;
use builder::{Property, PropertyValue, SceneEdit, ValueKind};
use iced::widget::{Column, column, row, text, text_input};
use iced::{Element, Fill};

/// The most rows shown at once; the filter narrows them.
const ROWS: usize = 60;
/// The most files offered at once.
const FILES: usize = 40;

const fn change(change: Change) -> Msg {
    Msg::Property(change)
}

fn typed<'a>(
    (label, name): (&'static str, &'static str),
    shown: &str,
    write: fn(String) -> Change,
    submit: Option<Msg>,
) -> Element<'a, Message> {
    let mut input = text_input(label, shown)
        .on_input(move |text| say(change(write(text))))
        .padding([4, 8])
        .size(12);
    if let Some(submit) = submit {
        input = input.on_submit(say(submit));
    }
    column![muted(label), crate::access::field(name, input)]
        .spacing(2)
        .into()
}

/// The values a list offers for a property of this kind.
fn offered(state: &State, kind: &ValueKind) -> Option<(Vec<(String, Msg)>, &'static str)> {
    let give = |value: PropertyValue| change(Change::Give(value));
    let typed = state.properties.typed.trim();
    match kind {
        ValueKind::Bool => {
            let both = [("true", true), ("false", false)];
            let both = both.map(|(word, held)| (word.to_owned(), give(PropertyValue::Bool(held))));
            Some((Vec::from(both), ""))
        }
        ValueKind::Resource(classes) => {
            let listing = state.listing.as_ref().and_then(|held| held.as_ref().ok());
            let files = listing.into_iter().flat_map(|held| held.resources.iter());
            let wanted = |class: &str| classes.iter().any(|held| held == class);
            let mut files: Vec<&(String, String)> = files
                .filter(|(path, _)| {
                    Some(path.as_str()) != state.scene.as_deref() && path.contains(typed)
                })
                .collect();
            // Those of the class asked for first; the engine tells of the rest.
            files.sort_by_key(|(_, class)| !wanted(class));
            let mut list = vec![(String::from("Nothing"), give(PropertyValue::Nothing))];
            list.extend(files.into_iter().take(FILES).map(|(path, class)| {
                let name = [path, "  · ", class].concat();
                (name, give(PropertyValue::Resource(path.clone())))
            }));
            Some((list, ""))
        }
        ValueKind::Node(_) => {
            let mut list = vec![(String::from("Nothing"), give(PropertyValue::Nothing))];
            list.extend(state.tree.rows().into_iter().map(|(at, _)| {
                let path = state.tree.path(at);
                let name = if path == "." {
                    String::from("Scene root")
                } else {
                    path.clone()
                };
                (name, give(PropertyValue::Node(path)))
            }));
            Some((list, ""))
        }
        _ => None,
    }
}

/// Where the value of the open property is written or chosen.
fn editor<'a>(state: &State, property: &Property) -> Element<'a, Message> {
    let mut held = column![].spacing(4);
    let typing = match &property.kind {
        ValueKind::Int => Some("Whole number"),
        ValueKind::Float => Some("Number"),
        ValueKind::Text => Some("Text"),
        ValueKind::Numbers(_) => Some("Numbers apart by commas"),
        ValueKind::Resource(_) => Some("Path such as res://icon.png"),
        ValueKind::Bool | ValueKind::Node(_) | ValueKind::Other => None,
    };
    if let Some(label) = typing {
        held = held.push(
            row![
                typed(
                    (label, "Value of the property"),
                    &state.properties.typed,
                    Change::Type,
                    Some(change(Change::Submit)),
                ),
                column![muted(" "), action("Set", Some(say(change(Change::Submit))))].spacing(2),
            ]
            .spacing(6),
        );
    }
    if let Some((list, none)) = offered(state, &property.kind) {
        held = held.push(choices(list, none));
    }
    if property.kind == ValueKind::Other {
        held = held.push(muted(
            "This kind of value is not typed here; it can be reset.",
        ));
    }
    held.into()
}

fn line<'a>(state: &State, property: &Property) -> Element<'a, Message> {
    let open = state.properties.open.as_deref() == Some(property.name.as_str());
    let style = if open { theme::selected } else { theme::flat };
    let mark = if property.overridden { " •" } else { "" };
    let name = [&property.name, mark].concat();
    let face = button(text(name).size(12))
        .padding([3, 7])
        .width(Fill)
        .style(style)
        .on_press(say(change(Change::Open(property.name.clone()))));
    let resettable = property.overridden
        || matches!(
            state.staged_for(&property.name),
            Some(SceneEdit::Set { .. })
        );
    let reset = resettable.then(|| say(change(Change::Reset(property.name.clone()))));
    let mut held = column![
        row![face, action("Reset", reset)].spacing(6),
        text(property.value.clone()).size(11)
    ]
    .spacing(1);
    if property.overridden {
        held = held.push(muted(["inherited: ", &property.inherited].concat()));
    }
    match state.staged_for(&property.name) {
        Some(SceneEdit::Set { value, .. }) => {
            held = held.push(muted(["staged: ", &valued(value)].concat()));
        }
        Some(SceneEdit::Reset { .. }) => {
            held = held.push(muted(["staged: reset to ", &property.inherited].concat()));
        }
        _ => {}
    }
    if open {
        held = held.push(editor(state, property));
    }
    held.into()
}

/// The section of the panel about the properties of the chosen node.
pub(super) fn properties<'a>(state: &State, can_read: bool) -> Column<'a, Message> {
    let reading = matches!(state.stage, Stage::Reading(_));
    let idle = matches!(state.stage, Stage::Idle | Stage::Proposed(..));
    let run = if reading {
        action("Stop", Some(say(Msg::Stop)))
    } else {
        action(
            "Read properties",
            (can_read && idle).then(|| say(Msg::Inspect)),
        )
    };
    let mut held = column![
        row![heading("Properties"), run]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center)
    ]
    .spacing(6);
    if reading {
        return held.push(muted("Godot is reading the node on a copy…"));
    }
    let Some(read) = state.inspection() else {
        return held.push(muted(
            "Read them to see what the node holds and what it inherits.",
        ));
    };
    let from = read.from.as_ref().map_or_else(
        || String::from("Inherited values are those of the class."),
        |scene| ["Inherited values come from ", scene, "."].concat(),
    );
    held = held
        .push(muted(from))
        .push(muted("• marks what this scene writes."));
    held = held.push(typed(
        ("Filter", "Filter of the properties"),
        &state.properties.filter,
        Change::Filter,
        None,
    ));
    let filter = state.properties.filter.trim().to_lowercase();
    let shown = |property: &&Property| property.name.to_lowercase().contains(&filter);
    // What this scene writes comes first.
    let written = read.properties.iter().filter(|held| held.overridden);
    let others = read.properties.iter().filter(|held| !held.overridden);
    let mut matching = written.chain(others).filter(shown);
    for property in matching.by_ref().take(ROWS) {
        held = held.push(line(state, property));
    }
    let left = matching.count();
    if left > 0 {
        let line = [&left.to_string(), " more; narrow the filter to see them."].concat();
        held = held.push(muted(line));
    }
    held
}
