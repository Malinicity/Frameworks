//! What to export the game with, and where to.

use super::{NARROW, answers, card, category, closes, field, message_text, primary, secondary};
use crate::access::button;
use crate::studio::Message;
use crate::studio::build::{Event, Form, Msg};
use crate::theme;
use crate::uniform::uniform;
use builder::Profile;
use iced::Element;
use iced::widget::{column, text, text_input};

fn say(event: Event) -> Message {
    Message::Build(Msg::Export(event))
}

pub(super) fn export(form: &Form) -> Element<'_, Message> {
    let colors = theme::colors();
    let presets = uniform(form.presets.iter().enumerate().map(|(at, preset)| {
        button(text(&preset.name).size(12).center())
            .padding([5, 10])
            .style(if at == form.chosen {
                theme::selected
            } else {
                theme::flat
            })
            .on_press(say(Event::Preset(at)))
    }));
    let mut body = column![
        message_text(
            "The saved documents of the project are built and installed in it, and Godot packages the game. A game that is already there stays until the new one is complete."
        ),
        category("Export"),
        field("Preset of the project", presets),
        field(
            "Game",
            crate::access::field(
                "Game",
                text_input("out/game.x86_64", &form.output)
                    .size(13)
                    .padding(8)
                    .on_input(|text| say(Event::Output(text)))
                    .on_submit(say(Event::Start)),
            ),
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
    let title = match form.profile {
        Profile::Debug => "Export the game · Debug",
        Profile::Release => "Export the game · Release",
    };
    let bar = answers([
        primary(start, Some(say(Event::Start))),
        secondary("Cancel", closes()),
    ]);
    card(title, closes(), body, bar, NARROW)
}
