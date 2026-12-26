//! What a new library would change in the scenes and resources of a project.

use super::{Buttons, WIDE, answers, card, closes, message_text};
use crate::studio::Message;
use crate::studio::files::Control;
use crate::theme;
use builder::Migration;
use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Fill};

/// How many of them are named; more are summed up.
const SHOWN: usize = 200;

pub(super) fn changes(made: &Migration, buttons: Buttons) -> Element<'static, Message> {
    let muted = theme::colors().muted;
    let mut list = column![].spacing(6);
    for held in made.uses.iter().take(SHOWN) {
        let (after, color) = match &held.proposed {
            Some(after) => (after.as_str(), theme::colors().green),
            None => ("Removed", theme::colors().red),
        };
        list = list.push(
            column![
                text([&held.file, " · ", &held.place].concat())
                    .size(11)
                    .color(muted),
                row![
                    text(held.held.clone()).size(12).width(Fill),
                    text("→").size(12).color(muted),
                    text(String::from(after)).size(12).color(color).width(Fill),
                ]
                .spacing(8),
            ]
            .spacing(2),
        );
    }
    let more = made.uses.len().saturating_sub(SHOWN);
    if more > 0 {
        list = list.push(text(["And ", &more.to_string(), " more"].concat()).size(12));
    }
    let groups = [
        ("Only you can change these", &made.mentions),
        ("Files that could not be read", &made.unread),
    ];
    for (title, held) in groups.into_iter().filter(|(_, held)| !held.is_empty()) {
        list = list.push(text(title).size(12).color(theme::colors().red));
        for line in held.iter().take(SHOWN) {
            list = list.push(text(line.clone()).size(12));
        }
    }
    let counts = [
        "Uses: ",
        &made.uses.len().to_string(),
        " · Mentions: ",
        &made.mentions.len().to_string(),
        " · Files not read: ",
        &made.unread.len().to_string(),
    ]
    .concat();
    let keep = buttons.secondary("Keep the old library", Control::Cancel);
    let (title, said, bar) = if made.blocked() {
        (
            "The new library cannot be installed",
            "These scenes or resources could not be inspected. Convert or repair them in Godot and build again. The installed library has not changed.",
            answers([keep]),
        )
    } else {
        let migrate = buttons.primary("Migrate", Control::Confirm);
        (
            "Scenes of your project use what changed",
            "Save and close these files in Godot first. Migrate changes them and puts the new library in your project; what they say now is kept in the folder of the editor.",
            answers([migrate, keep]),
        )
    };
    card(
        title,
        closes(),
        column![
            message_text(said),
            text(counts).size(11).color(muted),
            container(scrollable(list).width(Fill)).max_height(360),
        ]
        .spacing(12),
        bar,
        WIDE,
    )
}
