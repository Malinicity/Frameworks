//! The preferences: where the engine and the user's own project are, the
//! contrast of the interface and what a start opens.

use super::{WIDE, answers, authoring, card, category, closes, field, file, primary, secondary};
use crate::access::button;
use crate::studio::files::Action;
use crate::studio::settings::{Change, ENGINE_FIELD, Field, Form, Hint, PROJECT_FIELD, Section};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, checkbox, column, container, row, text, text_input};
use iced::{Element, Fill};

/// How wide the column of sections is.
const SIDE: u32 = 150;
/// What the fields of General take.
const SECTION_HEIGHT: u32 = 230;
const REOPEN: &str = "Reopen Last Project";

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
    let input = row![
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
    .spacing(8);
    field(
        item.label,
        column![input, hint(form.hint(item.field))].spacing(4),
    )
}

fn reopen_last(on: bool) -> Message {
    file(Action::Preference(Change::ReopenLast(on)))
}

/// Saved as it is made, so it needs a file to be saved in.
pub(in crate::studio) fn reopen(studio: &Studio, label: &'static str) -> Element<'static, Message> {
    switch(studio, "", label)
}

/// `name` is what the box is called where no label of its own says it.
fn switch(studio: &Studio, name: &'static str, label: &'static str) -> Element<'static, Message> {
    let on = studio.prefs.reopen_last_project;
    let kept = studio.preferences.is_some();
    let mut shown = checkbox(on)
        .on_toggle_maybe(kept.then_some(reopen_last))
        .size(14)
        .text_size(13);
    if !label.is_empty() {
        shown = shown.label(label);
    }
    crate::access::check(name, on, kept.then(|| reopen_last(!on)), shown)
}

fn sections(shown: Section) -> Element<'static, Message> {
    let mut list = column![].spacing(2).width(SIDE);
    for section in Section::ALL {
        let look = if section == shown {
            theme::selected
        } else {
            theme::flat
        };
        list = list.push(
            button(text(section.name()).size(13))
                .width(Fill)
                .padding([5, 10])
                .style(look)
                .on_press(file(Action::Preference(Change::Section(section)))),
        );
    }
    list.into()
}

fn general<'a>(studio: &'a Studio, form: &'a Form) -> Column<'a, Message> {
    let entries = ENTRIES.iter().fold(column![].spacing(12), |all, item| {
        all.push(entry(form, item))
    });
    column![
        entries,
        field(REOPEN, switch(studio, REOPEN, "")),
        text("Build and Run use the engine chosen here, else GDRUST_GODOT_BIN; Run uses the open project, else the sandbox. Changes apply to the next Build and Run.")
            .size(12)
            .color(theme::colors().muted),
    ]
}

pub(super) fn preferences<'a>(studio: &'a Studio, form: &'a Form) -> Element<'a, Message> {
    let shown = form.section();
    let content = match shown {
        Section::General => general(studio, form),
        Section::Appearance => {
            let high = theme::contrast() == theme::Contrast::High;
            let switch = secondary(if high { "On" } else { "Off" }, Some(Message::Contrast));
            column![field("Dark High Contrast", switch)]
        }
        Section::Authoring => column![authoring::section(&studio.authoring)],
    };
    let mut body = column![category(shown.name()), content.spacing(12)]
        .spacing(12)
        .width(Fill);
    if let Some(error) = form.error() {
        body = body.push(text(error.to_owned()).size(12).color(theme::colors().red));
    }
    if let Err(why) = studio.preferences_expected {
        let reload = file(Action::Preference(Change::Reload));
        body = body.push(
            row![
                text(why).size(12).color(theme::colors().red).width(Fill),
                secondary("Reload", Some(reload)),
            ]
            .spacing(8),
        );
    }
    let bar = answers([
        primary("Save", Some(file(Action::Submit))),
        secondary("Cancel", closes()),
    ]);
    // The window keeps its size from one section to another.
    let side = container(sections(shown)).height(SECTION_HEIGHT);
    let body = row![side, body].spacing(16);
    card("Preferences", closes(), body, bar, WIDE)
}
