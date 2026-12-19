//! The documents of the project that a new name changes.

use super::{Buttons, card, message_text};
use crate::studio::Message;
use crate::studio::files::Control;
use crate::studio::navigate::Spread;
use crate::theme;
use iced::Element;
use iced::widget::{column, container, row, scrollable, space, text};

pub(super) fn documents(spread: &Spread, buttons: Buttons) -> Element<'_, Message> {
    let mut list = column![].spacing(6);
    for (name, open) in spread.documents() {
        let state = if open { "Open" } else { "Will be opened" };
        list = list.push(row![
            text(name).size(12),
            space::horizontal(),
            text(state).size(12).color(theme::colors().muted),
        ]);
    }
    card(
        "Rename in the project",
        column![
            text(spread.title.as_str()).size(13),
            message_text(
                "These documents change and are saved together, with what they had unsaved: all of them or none. Each keeps its own Undo."
            ),
            container(scrollable(list)).max_height(320),
            row![
                space::horizontal(),
                buttons.secondary("Cancel", Control::Cancel),
                buttons.primary("Rename and save", Control::Confirm),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
}
