//! The controls of the commands that take something written: another type for the chosen node,
//! an instance made local, the clips of a player and a scene that inherits this one.

use super::{action, heading, muted, say, uniform};
use crate::studio::Message;
use crate::studio::resource_tools::compose::{
    Field, Form, Heir, Msg, Node, Origin, State, Written,
};
use crate::theme;
use builder::Looping;
use iced::widget::{Column, column, row, text_input};
use iced::{Element, Fill};

/// A named field of one line that says what is typed in it.
fn line<'a>(
    (label, name): (&'static str, &'static str),
    shown: &str,
    typed: impl Fn(String) -> Msg + 'a,
) -> Element<'a, Message> {
    let input = text_input(label, shown)
        .on_input(move |text| say(typed(text)))
        .padding([4, 8])
        .size(12);
    column![muted(label), crate::access::field(name, input)]
        .spacing(2)
        .width(Fill)
        .into()
}

fn field<'a>(
    words: (&'static str, &'static str),
    shown: &str,
    held: Field,
) -> Element<'a, Message> {
    line(words, shown, move |text| Msg::Type(held, text))
}

fn button<'a>(label: &'static str, message: Msg) -> Element<'a, Message> {
    uniform([action(label, Some(say(message)))]).fill().into()
}

/// What can be asked of the chosen node, under what the panel already offers.
pub(super) fn sections<'a>(
    mut held: Column<'a, Message>,
    state: &State,
    node: &Node,
) -> Column<'a, Message> {
    let typed = &state.typed;
    if !matches!(node.origin, Origin::Inherited(_)) {
        held = held.push(heading("Type")).push(
            row![
                field(
                    ("New type", "Class the chosen node is to be of"),
                    &typed.retype,
                    Field::Retype
                ),
                column![muted(" "), action("Change type", Some(say(Msg::Retype)))].spacing(2),
            ]
            .spacing(6),
        );
    }
    if node.parent.is_some() && matches!(node.origin, Origin::Instance(_)) {
        held = held
            .push(heading("Instance"))
            .push(button("Make local", Msg::MakeLocal));
    }
    if node.parent.is_none() && matches!(node.origin, Origin::Instance(_)) {
        held = held
            .push(heading("Inheritance"))
            .push(button("Clear inheritance", Msg::ClearInheritance));
    }
    if node.class == "AnimationPlayer" {
        held = clips(held, state);
    }
    held
}

fn clips<'a>(held: Column<'a, Message>, state: &State) -> Column<'a, Message> {
    let typed = &state.typed;
    let chosen = state.loops();
    let looped = |label: &'static str, looping: Looping| {
        let style = if chosen == Some(looping) {
            theme::selected
        } else {
            theme::control
        };
        crate::access::button(iced::widget::text(label).size(12).center())
            .padding([3, 7])
            .style(style)
            .on_press(say(Msg::Loop(looping)))
    };
    let kept = |label: &'static str, keep: bool| {
        let style = if state.keep == keep {
            theme::selected
        } else {
            theme::control
        };
        crate::access::button(iced::widget::text(label).size(12).center())
            .padding([3, 7])
            .style(style)
            .on_press(say(Msg::KeepTracks(keep)))
    };
    let mut held = held
        .push(heading("Clips"))
        .push(field(
            (
                "Copy the clips of the player at",
                "Player to copy clips from",
            ),
            &typed.source,
            Field::Source,
        ))
        .push(button("Copy clips", Msg::CopyClips))
        .push(
            row![
                field(("Clip", "Name of the clip"), &typed.clip, Field::Clip),
                field(
                    ("New name", "New name of the clip"),
                    &typed.renamed,
                    Field::Renamed
                ),
            ]
            .spacing(6),
        )
        .push(button("Rename clip", Msg::RenameClip))
        .push(heading("Key the clip"))
        .push(
            uniform([
                kept("Replace the clip", false),
                kept("Keep other tracks", true),
            ])
            .fill(),
        )
        .push(field(
            (
                if state.keep {
                    "Length (seconds, empty keeps it)"
                } else {
                    "Length (seconds)"
                },
                "Length of the clip",
            ),
            &typed.length,
            Field::Length,
        ))
        .push(
            uniform([
                looped("Once", Looping::Once),
                looped("Loop", Looping::Linear),
                looped("Ping-pong", Looping::PingPong),
            ])
            .fill(),
        );
    for (place, track) in state.tracks.iter().enumerate() {
        let line = [&place.saturating_add(1).to_string(), ". ", &said(track)].concat();
        held = held.push(muted(line));
    }
    held.push(
        row![
            field(
                ("Node the track moves", "Node of the track"),
                &typed.track,
                Field::Track
            ),
            field(
                ("Bone (optional)", "Bone of the track"),
                &typed.bone,
                Field::Bone
            ),
        ]
        .spacing(6),
    )
    .push(field(
        ("Property, such as position", "Property of the track"),
        &typed.property,
        Field::Property,
    ))
    .push(field(
        ("Or a method to call", "Method the track calls"),
        &typed.method,
        Field::Method,
    ))
    .push(field(
        (
            "Keys, such as 0: 0, 0; 1.2: 4, 0 · calls, such as 0.4: 1 | 2",
            "Keys of the track",
        ),
        &typed.keys,
        Field::Keys,
    ))
    .push(
        uniform([
            action("Add track", Some(say(Msg::AddTrack))),
            action(
                "Remove last track",
                (!state.tracks.is_empty()).then(|| say(Msg::DropTrack)),
            ),
            action("Key clip", Some(say(Msg::Key))),
        ])
        .fill(),
    )
}

/// One track written for the clip, in a line.
fn said(track: &Written) -> String {
    match track {
        Written::Moved(track) => {
            let bone = track.bone.iter().flat_map(|bone| [" · bone ", bone]);
            [
                &track.node,
                &bone.collect::<String>(),
                " · ",
                &track.property,
                " · ",
                &track.keys.len().to_string(),
                " keys",
            ]
            .concat()
        }
        Written::Called(track) => {
            let methods = track.calls.iter().map(|call| call.method.as_str());
            let methods = methods.collect::<Vec<_>>().join(", ");
            [&track.node, " · calls ", &methods].concat()
        }
    }
}

/// The form of a scene that inherits the one being composed.
pub(super) fn inherited<'a>(
    state: &State,
    form: &Form,
    blocked: Option<&'static str>,
) -> Element<'a, Message> {
    let base = state.scene.as_deref();
    let title = ["New scene inheriting ", base.map_or("", |held| held)].concat();
    let can_create = blocked.is_none() && form.ready(base);
    let create = can_create.then(|| say(Msg::Heir(Heir::Create)));
    column![
        muted(title),
        row![
            line(
                ("res://….tscn", "Path of the new scene"),
                &form.scene,
                |text| Msg::Heir(Heir::Path(text))
            ),
            line(
                ("Name of its root", "Name of the root of the new scene"),
                &form.name,
                |text| Msg::Heir(Heir::Name(text))
            ),
        ]
        .spacing(6),
        uniform([
            action("Preview", Some(say(Msg::Heir(Heir::Preview)))),
            action("Create", create),
            action("Cancel", Some(say(Msg::Heir(Heir::Close)))),
        ]),
    ]
    .spacing(4)
    .padding([4, 10])
    .into()
}
