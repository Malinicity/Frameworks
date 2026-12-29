//! The line under the workspace: the project, the build and the document.

use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{container, row, text};
use iced::{Element, Fill};

pub(in crate::studio) const FOOT_HEIGHT: u32 = 28;

impl Studio {
    pub(super) fn footer(&self) -> Element<'_, Message> {
        // Green or red is what the last check of the environment answered.
        let environment = match self.authoring.ready() {
            Some(true) => theme::colors().green,
            Some(false) => theme::colors().red,
            None => theme::colors().muted,
        };
        let footer = row![
            text("●").size(10).color(environment),
            text("Project:").size(11),
            text(self.project_name()).size(11),
            text(self.build.profile_text()).size(11),
            text("│").size(11).color(theme::colors().muted),
            text(self.build_label())
                .size(11)
                .color(theme::colors().muted),
            self.document_state(),
            text("Rev").size(11),
            text(self.workspace.revision()).size(11),
            crate::access::status(
                text(self.footer_status())
                    .size(11)
                    .color(theme::colors().muted)
                    .width(Fill)
            ),
            row![
                text(self.selection.len() + usize::from(self.selected_frame.is_some())).size(11),
                text(" selected").size(11)
            ],
            self.zoom_button(),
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
