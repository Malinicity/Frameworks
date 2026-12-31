//! The file whose import is chosen, its options and Reimport.

use super::{Buttons, WIDE, answers, card, closes};
use crate::dropdown::pick_list;
use crate::studio::Message;
use crate::studio::files::Control;
use crate::studio::import_options::{Form, Msg};
use crate::theme;
use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Element, Fill};

const fn say(msg: Msg) -> Message {
    Message::ImportOptions(msg)
}

pub(super) fn options<'a>(form: &'a Form, buttons: Buttons) -> Element<'a, Message> {
    let muted = theme::colors().muted;
    let file = pick_list(form.files.as_slice(), form.path.as_ref(), |path| {
        say(Msg::Pick(path))
    })
    .placeholder("A file of the project")
    .text_size(12)
    .width(Fill);
    let mut list = column![].spacing(6);
    let options = form.record.iter().flat_map(|record| &record.options);
    for (at, (option, value)) in options.zip(&form.values).enumerate() {
        let held = text_input("", value)
            .on_input(move |value| say(Msg::Set(at, value)))
            .size(12)
            .width(160);
        let mut line = row![text(option.name.as_str()).size(12).width(Fill), held].spacing(8);
        if !option.choices.is_empty() {
            let chosen = value.parse::<usize>().ok();
            let chosen = chosen.and_then(|held| option.choices.get(held).copied());
            let choice = pick_list(option.choices, chosen, move |name| {
                let number = option.choices.iter().position(|held| *held == name);
                let number = number.map_or_else(String::new, |held| held.to_string());
                say(Msg::Set(at, number))
            });
            line = line.push(choice.text_size(12));
        }
        list = list.push(line);
    }
    let extracted = form.record.iter().flat_map(|record| &record.extracted);
    for picture in extracted {
        let line = ["Extracted: ", picture].concat();
        list = list.push(text(line).size(11).color(muted));
    }
    let ready = form.path.is_some() && !form.running;
    let reimport = button(text("Reimport").size(12))
        .padding([6, 14])
        .style(theme::control)
        .on_press_maybe(ready.then(|| say(Msg::Reimport)));
    let bar = answers([reimport.into(), buttons.secondary("Close", Control::Cancel)]);
    let note = if form.running {
        "Importing…"
    } else {
        form.note.as_deref().map_or("", |held| held)
    };
    card(
        "Import Options",
        closes(),
        column![
            file,
            container(scrollable(list).width(Fill)).max_height(360),
            text(note).size(11).color(muted),
        ]
        .spacing(12),
        bar,
        WIDE,
    )
}
