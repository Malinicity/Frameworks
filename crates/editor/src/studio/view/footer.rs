//! The line under the workspace: the project, the build and the document.

use super::flat;
use crate::studio::help::Aid;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{container, row, text};
use iced::{Element, Fill};

pub(in crate::studio) const FOOT_HEIGHT: u32 = 28;

impl Studio {
    pub(super) fn footer(&self) -> Element<'_, Message> {
        let footer = row![
            text("●").size(10).color(theme::colors().red),
            text("Project:").size(11),
            text(self.project_name()).size(11),
            text(self.build.profile_text()).size(11),
            text("│").size(11).color(theme::colors().muted),
            text("Target: Godot 4.8").size(11),
            text(self.build_label())
                .size(11)
                .color(theme::colors().muted),
            self.document_state(),
            text("Rev").size(11),
            text(self.workspace.revision()).size(11),
            crate::access::status(
                text(self.status)
                    .size(11)
                    .color(theme::colors().muted)
                    .width(Fill)
            ),
            row![
                text(self.selection.len() + usize::from(self.selected_frame.is_some())).size(11),
                text(" selected").size(11)
            ],
            self.zoom_button(),
            flat("Iced 0.14", Some(Message::Aid(Aid::About)), false),
        ]
        .spacing(9)
        .align_y(iced::alignment::Vertical::Center);
        container(footer)
            .padding([0, 10])
            .height(FOOT_HEIGHT - 1)
            .align_y(iced::alignment::Vertical::Center)
            .style(|_| theme::surface(theme::colors().title))
            .into()
    }
}
