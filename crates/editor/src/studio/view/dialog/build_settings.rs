//! The profile a build uses, and what it builds for.

use super::{card, file, line, message_text, secondary};
use crate::access::button;
use crate::studio::build::Msg;
use crate::studio::files::Action;
use crate::studio::{Message, Studio};
use crate::theme;
use builder::Profile;
use iced::Element;
use iced::widget::{column, row, space, text};

/// What the generated crate is built for, which no choice changes.
const PLATFORM: &str = "Windows x86_64 · MSVC";

fn fact<'a>(name: &'a str, value: String) -> Element<'a, Message> {
    row![
        text(name).size(12).color(theme::colors().muted).width(110),
        text(value).size(12).wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .into()
}

pub(super) fn build_settings(studio: &Studio) -> Element<'_, Message> {
    let current = studio.build.profile();
    let mut choices = row![].spacing(6);
    for (label, profile) in [("Debug", Profile::Debug), ("Release", Profile::Release)] {
        let chosen = profile == current;
        choices = choices.push(
            button(text(label).size(12))
                .padding([5, 10])
                .style(if chosen { theme::selected } else { theme::flat })
                .on_press_maybe((!chosen).then_some(Message::Build(Msg::Profile))),
        );
    }
    let engine = match crate::studio::run::project::engine(studio.prefs.engine.as_deref()) {
        Ok(engine) => crate::storage::display(&engine),
        Err(why) => why.to_owned(),
    };
    let folder = studio.build.store.as_deref().map_or_else(
        || String::from("There is no state folder to build in"),
        crate::storage::display,
    );
    let body = column![
        message_text(
            "Build, Run and Export use this profile. Release is optimized and is not debugged."
        ),
        choices,
        line(),
        fact("Target", PLATFORM.to_owned()),
        fact("Godot", engine),
        fact("Build folder", folder),
        row![
            space::horizontal(),
            secondary("Close", Some(file(Action::Cancel))),
        ],
    ]
    .spacing(10);
    card("Build settings", body)
}
