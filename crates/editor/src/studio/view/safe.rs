//! The bar of a session in Safe Mode, over the Workspace.

use super::line;
use crate::access::{button, reachable};
use crate::storage;
use crate::studio::files::Action;
use crate::studio::trust::SAFE_MODE;
use crate::studio::welcome::Msg;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, space, text};
use iced::{Element, Fill};

impl Studio {
    /// Nothing while the project may run. It names the root it would allow.
    pub(super) fn safe_bar(&self) -> Element<'_, Message> {
        let Some(root) = self.safe_root() else {
            return space::horizontal().height(0).into();
        };
        let trust = reachable(|| {
            Element::from(
                button(text("Trust Project").size(13))
                    .padding([4, 10])
                    .style(theme::control)
                    .on_press(Message::File(Action::Hub(Msg::TrustProject))),
            )
        });
        let shown = row![
            text(SAFE_MODE).size(12).color(theme::colors().accent),
            text(storage::display(root))
                .size(11)
                .color(theme::colors().muted)
                .wrapping(text::Wrapping::Glyph)
                .width(Fill),
            trust,
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        column![
            container(shown)
                .padding([4, 10])
                .width(Fill)
                .style(|_| theme::surface(theme::colors().raised)),
            line()
        ]
        .into()
    }
}
