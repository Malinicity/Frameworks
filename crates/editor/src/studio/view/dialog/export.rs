//! What to export the game with, and where to.

use super::{card, file, message_text, primary, secondary};
use crate::access::button;
use crate::studio::Message;
use crate::studio::build::{Event, Form, Msg};
use crate::studio::files::Action;
use crate::theme;
use builder::Profile;
use iced::Element;
use iced::widget::{column, row, space, text, text_input};

fn say(event: Event) -> Message {
    Message::Build(Msg::Export(event))
}

pub(super) fn export(form: &Form) -> Element<'_, Message> {
    let colors = theme::colors();
    let mut presets = row![].spacing(6);
    for (at, preset) in form.presets.iter().enumerate() {
        presets = presets.push(
            button(text(&preset.name).size(12))
                .padding([5, 10])
                .style(if at == form.chosen {
                    theme::selected
                } else {
                    theme::flat
                })
                .on_press(say(Event::Preset(at))),
        );
    }
    let mut body = column![
        message_text(
            "The saved documents of the project are built and installed in it, and Godot packages the game. A game that is already there stays until the new one is complete."
        ),
        text("Preset of the project").size(12).color(colors.muted),
        presets.wrap(),
        text("Game").size(12).color(colors.muted),
        crate::access::field(
            "Game",
            text_input("out/game.exe", &form.output)
                .size(13)
                .padding(8)
                .on_input(|text| say(Event::Output(text)))
                .on_submit(say(Event::Start)),
        ),
    ]
    .spacing(8);
    if let Some(error) = form.error {
        body = body.push(text(error).size(12).color(colors.red));
    }
    if form.replaces {
        let asked = "Replace files belonging to this earlier Frameworks export? Unrecognized or changed files will not be overwritten.";
        body = body.push(text(asked).size(12));
    }
    let start = if form.replaces {
        "Replace the game that is there"
    } else {
        "Export"
    };
    card(
        match form.profile {
            Profile::Debug => "Export the game · Debug",
            Profile::Release => "Export the game · Release",
        },
        body.push(
            row![
                space::horizontal(),
                secondary("Cancel", Some(file(Action::Cancel))),
                primary(start, Some(say(Event::Start))),
            ]
            .spacing(8),
        ),
    )
}
