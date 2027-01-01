//! The file that was chosen, where in the project it goes and Import.

use super::{Buttons, NARROW, answers, card, closes};
use crate::studio::Message;
use crate::studio::files::Control;
use crate::studio::import_file::{Form, Msg};
use crate::theme;
use iced::widget::{button, column, text, text_input};
use iced::{Element, Fill};

const fn say(msg: Msg) -> Message {
    Message::ImportFile(msg)
}

pub(super) fn import<'a>(form: &'a Form, buttons: Buttons) -> Element<'a, Message> {
    let muted = theme::colors().muted;
    let ready = !form.running && !form.destination.is_empty();
    let into = text_input("res://", &form.destination)
        .on_input(|typed| say(Msg::Destination(typed)))
        .on_submit_maybe(ready.then(|| say(Msg::Import)))
        .size(12)
        .width(Fill);
    let word = if form.replacing.is_some() {
        "Replace"
    } else {
        "Import"
    };
    let accept = button(text(word).size(12))
        .padding([6, 14])
        .style(theme::primary)
        .on_press_maybe(ready.then(|| say(Msg::Import)));
    let bar = answers([accept.into(), buttons.secondary("Close", Control::Cancel)]);
    let note = if form.running {
        "Importing…"
    } else {
        form.note.as_deref().map_or("", |held| held)
    };
    card(
        "Import File",
        closes(),
        column![
            text(form.source.to_string_lossy()).size(12),
            text("Into the project as").size(11).color(muted),
            into,
            text(note).size(11).color(muted),
        ]
        .spacing(8),
        bar,
        NARROW,
    )
}
