//! Project Settings: the name, the main scene, the input map, the layer names
//! and the world capacity of the open project.

mod layers;

use super::{WIDE, answers, card, category, closes, field, file, primary, secondary};
use crate::dropdown::pick_list;
use crate::studio::Message;
use crate::studio::files::Action;
use crate::studio::project_settings::images::SHOWN;
use crate::studio::project_settings::input::{Msg as Input, Row};
use crate::studio::project_settings::{Capture, Form, Msg, NAME_FIELD};
use crate::theme;
use builder::{DEADZONE, InputEvent, Modifiers, joy_axes, joy_buttons, mouse_buttons};
use compiler::WorldLimit;
use iced::widget::{column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Fill};
use std::fmt;

/// How tall the input map is before it scrolls, which leaves room in the window
/// for the capacities under it.
const MAP_HEIGHT: u32 = 220;

fn say(message: Msg) -> Message {
    file(Action::ProjectSettings(message))
}

fn input(message: Input) -> Message {
    say(Msg::Input(message))
}

fn label<'a>(content: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(12).color(theme::colors().muted).into()
}

/// What can be picked from a list instead of pressed.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Offer(InputEvent);

impl fmt::Display for Offer {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0.label())
    }
}

fn offers() -> Vec<Offer> {
    let mouse = mouse_buttons().map(|(button, _)| InputEvent::Mouse {
        button,
        modifiers: Modifiers::default(),
    });
    let buttons = joy_buttons().map(|(button, _)| InputEvent::JoyButton { button });
    let axes = joy_axes()
        .flat_map(|(axis, _)| [false, true].map(|positive| InputEvent::JoyAxis { axis, positive }));
    buttons.chain(axes).chain(mouse).map(Offer).collect()
}

/// The events an action is bound to, each with what takes it away.
fn bound(at: usize, held: &Row) -> Element<'_, Message> {
    let action = held.action();
    if action.events.is_empty() {
        return label("No events");
    }
    let rows = action.events.iter().enumerate().map(|(binding, event)| {
        let remove = action.editable().then(|| input(Input::Unbind(at, binding)));
        row![
            text(event.label()).size(12).width(Fill),
            super::action("Remove event", remove).padding([2, 8]),
        ]
        .align_y(Alignment::Center)
        .spacing(8)
        .into()
    });
    column(rows).spacing(4).into()
}

fn action_of<'a>(at: usize, held: &'a Row, listening: bool) -> Element<'a, Message> {
    let action = held.action();
    let remove = super::action("Remove action", Some(input(Input::Remove(at))));
    let mut head = row![text(action.name.as_str()).size(13).width(Fill)]
        .spacing(8)
        .align_y(Alignment::Center);
    if !action.editable() {
        let head = head.push(label("Kept as written")).push(remove);
        return head.into();
    }
    let typed = move |held| input(Input::Deadzone(at, held));
    let deadzone = text_input(&DEADZONE.to_string(), held.deadzone())
        .size(12)
        .width(64)
        .on_input(typed);
    let take = move |offer: Offer| input(Input::Bind(at, offer.0));
    let list = pick_list(offers(), None::<Offer>, take)
        .placeholder("Add mouse or gamepad")
        .text_size(12);
    let listen = super::action("Add key or mouse", Some(input(Input::Listen(at))));
    head = head
        .push(label("Dead zone"))
        .push(crate::access::field("Dead zone", deadzone))
        .push(listen)
        .push(crate::access::choice(
            "Add mouse or gamepad",
            offers(),
            None,
            take,
            list,
        ))
        .push(remove);
    let mut body = column![head, bound(at, held)].spacing(6);
    if listening {
        let asked = container(
            text("Press a key, or click or scroll in this box")
                .size(13)
                .center(),
        )
        .style(theme::category)
        .padding(14)
        .width(Fill);
        let take = move |event| input(Input::Bind(at, event));
        let stop = super::action("Stop listening", Some(input(Input::Stop)));
        body = body.push(Capture::new(asked, take)).push(stop);
    }
    body.into()
}

fn input_map(form: &Form) -> Element<'_, Message> {
    let panel = form.input();
    let actions = panel
        .rows()
        .iter()
        .enumerate()
        .map(|(at, held)| action_of(at, held, panel.listening() == Some(at)));
    let typed = |name| input(Input::Name(name));
    let name = text_input("New action name", panel.name())
        .size(13)
        .padding(8)
        .on_input_maybe(form.ready().then_some(typed))
        .on_submit(input(Input::Add));
    let add = form.ready().then(|| input(Input::Add));
    let new = row![
        crate::access::field("New action name", name),
        super::action("Add Action", add),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let list: Element<'_, Message> = if panel.rows().is_empty() {
        label("The project declares no input actions.")
    } else {
        let list = column(actions).spacing(14).padding([0, 12]);
        container(scrollable(list).width(Fill))
            .max_height(MAP_HEIGHT)
            .into()
    };
    column![category("Input Map"), list, new].spacing(12).into()
}

/// What a capacity of the world is called here.
const fn capacity_name(limit: WorldLimit) -> &'static str {
    match limit {
        WorldLimit::Entities => "Entities",
        WorldLimit::Tags => "Tags per entity",
        WorldLimit::Attributes => "Attributes",
        WorldLimit::Modifiers => "Modifiers",
        WorldLimit::Effects => "Active effects",
        WorldLimit::Abilities => "Abilities",
        WorldLimit::Instances => "Ability instances",
        WorldLimit::Tasks => "Tasks",
        WorldLimit::Commands => "Queued commands",
        WorldLimit::Receipts => "Receipts",
    }
}

/// One capacity: its name over a field that shows the default while empty.
fn capacity_field(form: &Form, limit: WorldLimit) -> Element<'_, Message> {
    let typed = move |held| say(Msg::Limit(limit, held));
    let name = capacity_name(limit);
    let value = text_input(&limit.standard().to_string(), form.limit(limit))
        .size(13)
        .padding(6)
        .on_input(typed)
        .on_submit(file(Action::Submit));
    column![label(name), crate::access::field(name, value)]
        .spacing(2)
        .width(Fill)
        .into()
}

/// The capacities of the world of the game, five to a line.
fn capacity(form: &Form) -> Element<'_, Message> {
    let lines = WorldLimit::ALL.chunks(5).map(|line| {
        let fields = line.iter().map(|&limit| capacity_field(form, limit));
        row(fields).spacing(8).into()
    });
    column![
        category("World Capacity"),
        column(lines).spacing(6),
        label(form.capacity_summary()),
    ]
    .spacing(8)
    .into()
}

/// The images of the game: the `res://` path of a file, empty for the engine's.
fn images(form: &Form) -> Element<'_, Message> {
    let mut body = column![category("Images")].spacing(8);
    for (key, name) in SHOWN {
        let typed = move |held| say(Msg::Image(key, held));
        let path = text_input("res:// path of an image of the project", form.image(key))
            .size(13)
            .padding(6)
            .on_input(typed)
            .on_submit(file(Action::Submit));
        body = body.push(field(name, crate::access::field(name, path)));
    }
    body.into()
}

pub(super) fn project(form: &Form) -> Element<'_, Message> {
    let ready = form.ready();
    let typed = |name| say(Msg::Name(name));
    let name = text_input("Project name", form.name())
        .id(NAME_FIELD)
        .size(13)
        .padding(8)
        .on_input_maybe(ready.then_some(typed))
        .on_submit(file(Action::Submit));
    let take = |scene| say(Msg::Scene(scene));
    let scenes = form.choices().to_vec();
    let current = ready.then(|| form.scene().clone());
    let list = pick_list(scenes.clone(), current.clone(), take)
        .text_size(13)
        .padding(8)
        .width(Fill);
    let mut body = column![
        category("Project"),
        field("Project name", crate::access::field("Project name", name)),
        field(
            "Main scene",
            crate::access::choice("Main scene", scenes, current, take, list)
        ),
    ]
    .spacing(12);
    if ready {
        body = body
            .push(images(form))
            .push(input_map(form))
            .push(layers::layer_names(form))
            .push(capacity(form));
    }
    if let Some(error) = form.error() {
        body = body.push(text(error).size(12).color(theme::colors().red));
    } else if form.saving() {
        body = body.push(label("Saving project.godot…"));
    } else if !ready {
        body = body.push(label("Reading project.godot…"));
    }
    let save = (ready && !form.saving()).then(|| file(Action::Submit));
    let bar = answers([primary("Save", save), secondary("Cancel", closes())]);
    card("Project Settings", closes(), body, bar, WIDE)
}
