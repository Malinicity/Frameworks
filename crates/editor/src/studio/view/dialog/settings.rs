//! The preferences: where the engine and the user's own project are, the
//! contrast of the interface and what a start opens.

use super::{authoring, card, file, primary, secondary};
use crate::studio::files::Action;
use crate::studio::settings::{Change, ENGINE_FIELD, Field, Form, Hint, PROJECT_FIELD};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::Element;
use iced::widget::{checkbox, column, row, space, text, text_input};

struct Entry {
    field: Field,
    id: &'static str,
    label: &'static str,
    placeholder: &'static str,
}

const ENTRIES: [Entry; 2] = [
    Entry {
        field: Field::Engine,
        id: ENGINE_FIELD,
        label: "Godot 4.8 executable",
        placeholder: r"C:\Godot\Godot_v4.8-stable_win64.exe",
    },
    Entry {
        field: Field::Project,
        id: PROJECT_FIELD,
        label: "Game project folder",
        placeholder: r"Folder with project.godot",
    },
];

fn hint(found: &Hint) -> Element<'static, Message> {
    let colors = theme::colors();
    match found {
        Hint::Default(about) => text(*about).size(12).color(colors.muted),
        Hint::Found => text("Found").size(12).color(colors.green),
        Hint::Problem(why) => text(why.clone()).size(12).color(colors.red),
    }
    .into()
}

fn entry<'a>(form: &'a Form, item: &'a Entry) -> Element<'a, Message> {
    let typed = move |value| file(Action::Setting(item.field, value));
    let value = form.text(item.field);
    column![
        text(item.label).size(12).color(theme::colors().muted),
        row![
            crate::access::field(
                item.label,
                text_input(item.placeholder, value)
                    .id(item.id)
                    .size(13)
                    .padding(8)
                    .on_input(typed)
                    .on_submit(file(Action::Submit))
            ),
            secondary(
                "Default",
                (!value.is_empty()).then(|| file(Action::ClearSetting(item.field)))
            ),
        ]
        .spacing(8),
        hint(form.hint(item.field)),
    ]
    .spacing(4)
    .into()
}

fn reopen_last(on: bool) -> Message {
    file(Action::Preference(Change::ReopenLast(on)))
}

/// Saved as it is made, so it needs a file to be saved in.
pub(in crate::studio) fn reopen(studio: &Studio, label: &'static str) -> Element<'static, Message> {
    let on = studio.prefs.reopen_last_project;
    let kept = studio.preferences.is_some();
    let shown = checkbox(on)
        .label(label)
        .on_toggle_maybe(kept.then_some(reopen_last))
        .size(14)
        .text_size(13);
    crate::access::check("", on, kept.then(|| reopen_last(!on)), shown)
}

pub(super) fn preferences<'a>(studio: &'a Studio, form: &'a Form) -> Element<'a, Message> {
    let high = crate::theme::contrast() == crate::theme::Contrast::High;
    let mut body = column![
            ENTRIES
                .iter()
                .fold(column![].spacing(12), |all, item| all.push(entry(form, item))),
            row![
                text("Dark High Contrast").size(13).color(theme::colors().text),
                space::horizontal(),
                secondary(if high { "On" } else { "Off" }, Some(Message::Contrast)),
            ]
            .align_y(iced::Alignment::Center),
            reopen(studio, "Reopen Last Project"),
            text("Build and Run use the engine chosen here, else GDRUST_GODOT_BIN; Run uses the open project, else the sandbox. Changes apply to the next Build and Run.")
                .size(12)
                .color(theme::colors().muted),
            authoring::section(&studio.authoring),
        ]
        .spacing(12);
    if let Some(error) = form.error() {
        body = body.push(text(error.to_owned()).size(12).color(theme::colors().red));
    }
    if let Err(why) = studio.preferences_expected {
        let reload = file(Action::Preference(Change::Reload));
        body = body.push(
            row![
                text(why)
                    .size(12)
                    .color(theme::colors().red)
                    .width(iced::Fill),
                secondary("Reload", Some(reload)),
            ]
            .spacing(8),
        );
    }
    card(
        "Preferences",
        body.push(
            row![
                space::horizontal(),
                secondary("Cancel", Some(file(Action::Cancel))),
                primary("Save", Some(file(Action::Submit))),
            ]
            .spacing(8),
        ),
    )
}
