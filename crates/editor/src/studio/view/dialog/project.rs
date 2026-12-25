//! Project Settings: the name and the main scene of the open project.

use super::{card, file, primary, secondary};
use crate::studio::Message;
use crate::studio::files::Action;
use crate::studio::project_settings::{Form, Msg, NAME_FIELD};
use crate::theme;
use iced::widget::{column, pick_list, row, space, text, text_input};
use iced::{Element, Fill};

fn say(message: Msg) -> Message {
    file(Action::ProjectSettings(message))
}

fn label(content: &str) -> Element<'_, Message> {
    text(content).size(12).color(theme::colors().muted).into()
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
        column![
            label("Project name"),
            crate::access::field("Project name", name)
        ]
        .spacing(4),
        column![
            label("Main scene"),
            crate::access::choice("Main scene", scenes, current, take, list)
        ]
        .spacing(4),
    ]
    .spacing(12);
    if let Some(error) = form.error() {
        body = body.push(text(error).size(12).color(theme::colors().red));
    } else if !ready {
        body = body.push(label("Reading project.godot…"));
    }
    let save = (ready && !form.saving()).then(|| file(Action::Submit));
    card(
        "Project Settings",
        body.push(
            row![
                space::horizontal(),
                secondary("Cancel", Some(file(Action::Cancel))),
                primary("Save", save),
            ]
            .spacing(8),
        ),
    )
}
