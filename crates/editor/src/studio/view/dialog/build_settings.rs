//! The profile a build uses, and what it builds for.

use super::{NARROW, answers, card, category, closes, field, message_text, secondary};
use crate::access::button;
use crate::studio::build::Msg;
use crate::studio::{Message, Studio};
use crate::theme;
use builder::Profile;
use iced::Element;
use iced::widget::{column, row, text};

/// What the generated crate is built for, which no choice changes.
const PLATFORM: &str = "Windows x86_64 · MSVC";

fn fact<'a>(name: &'a str, value: String) -> Element<'a, Message> {
    field(
        name,
        text(value).size(12).wrapping(text::Wrapping::WordOrGlyph),
    )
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
        category("Build"),
        message_text(
            "Build, Run and Export use this profile. Release is optimized and is not debugged."
        ),
        field("Profile", choices),
        fact("Target", PLATFORM.to_owned()),
        fact("Godot", engine),
        fact("Build folder", folder),
    ]
    .spacing(10);
    let bar = answers([secondary("Close", closes())]);
    card("Build settings", closes(), body, bar, NARROW)
}
