//! The name form and the deletion question of a graph.

use super::{Buttons, card, file, message_text, primary, secondary};
use crate::studio::files::{Action, Control, GRAPH_FIELD_ID, NameForm, NameTarget, Offers};
use crate::studio::{GraphTab, Message, Studio};
use crate::theme;
use iced::Element;
use iced::widget::{column, container, row, scrollable, space, text, text_input};

pub(super) fn name_form(form: &NameForm) -> Element<'_, Message> {
    let (title, accept) = match form.target() {
        NameTarget::New { .. } => ("New graph", "Create"),
        NameTarget::Rename(_) => ("Rename graph", "Rename"),
    };
    let mut body = column![
        text_input("Graph name", form.name())
            .id(GRAPH_FIELD_ID)
            .size(13)
            .padding(8)
            .on_input(|value| file(Action::Name(value)))
            .on_submit(file(Action::Submit))
    ]
    .spacing(12);
    if let Some(error) = form.error() {
        body = body.push(text(error).size(12).color(theme::colors().red));
    }
    card(
        title,
        body.push(
            row![
                space::horizontal(),
                secondary("Cancel", Some(file(Action::Cancel))),
                primary(accept, Some(file(Action::Submit))),
            ]
            .spacing(8),
        ),
    )
}

pub(super) fn connections(list: &Offers, buttons: Buttons) -> Element<'_, Message> {
    let mut choices = column![].spacing(6);
    for (index, offer) in list.offers().iter().enumerate() {
        choices = choices.push(buttons.secondary(offer.label(), Control::Connect(index)));
    }
    card(
        "Connect pins",
        column![
            container(scrollable(choices)).max_height(super::LIST_HEIGHT + 40),
            row![
                space::horizontal(),
                buttons.secondary("Cancel", Control::Cancel),
            ]
        ]
        .spacing(12),
    )
}

impl Studio {
    pub(super) fn deletion(&self, tab: GraphTab, buttons: Buttons) -> Element<'_, Message> {
        card(
            "Delete graph?",
            column![
                text(self.workspace.label(tab)).size(14).color(theme::colors().accent),
                message_text(
                    "The graph and everything in it leave the document. Undo restores them until the document is closed."
                ),
                row![
                    space::horizontal(),
                    buttons.secondary("Cancel", Control::Cancel),
                    buttons.secondary("Delete graph", Control::Confirm),
                ]
                .spacing(8),
            ]
            .spacing(12),
        )
    }
}
