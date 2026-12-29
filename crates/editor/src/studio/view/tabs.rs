//! Open graph tabs and the saved state of their documents.

use super::{Icon, chip, icon_action};
use crate::access::button;
use crate::studio::files::GraphCommand;
use crate::studio::menu::Command;
use crate::studio::{GraphTab, Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{container, row, scrollable, space, stack, text};
use iced::{Element, Fill, Padding};

/// What the label of a tab leaves free for its close button.
const CLOSE_ROOM: f32 = 34.0;

impl Studio {
    pub(super) fn tab_strip(&self) -> Element<'_, Message> {
        let several = self.workspace.documents().len() > 1;
        let open = self.workspace.tabs().iter();
        let open = uniform(open.map(|tab| self.tab(*tab, several))).spacing(3.0);
        let new = Command::Graph(GraphCommand::New).message(self);
        let add = icon_action(Icon::Plus, "", new, false, false).name("New graph");
        let tabs = row![open, add]
            .spacing(3)
            .align_y(iced::alignment::Vertical::Center);
        row![
            scrollable(tabs)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Fill),
            space::horizontal().width(0),
        ]
        .align_y(iced::alignment::Vertical::Center)
        .into()
    }

    fn tab(&self, tab: GraphTab, several: bool) -> Element<'_, Message> {
        let active = tab == self.workspace.active;
        let color = if active {
            theme::colors().accent
        } else {
            theme::colors().text
        };
        let mut content = row![
            Icon::Graph.view(color),
            text(self.workspace.label(tab)).size(13),
        ]
        .spacing(7)
        .align_y(iced::alignment::Vertical::Center);
        if let Some(document) = self.workspace.get(tab.document()) {
            if several {
                content = content.push(text(document.name()).size(11).color(theme::colors().muted));
            }
            if document.is_dirty() {
                content = content.push(text("●").size(9).color(theme::colors().accent));
            }
        }
        // Every tab is as wide as the widest: what it says is centred in it and
        // its close button lies over its right end.
        let open = button(container(content).align_x(iced::alignment::Horizontal::Center))
            .padding(Padding {
                top: 5.0,
                bottom: 5.0,
                left: 8.0,
                right: CLOSE_ROOM,
            })
            .style(theme::tab(active))
            .on_press(Message::OpenGraph(tab));
        let close = chip("×", Some(Message::CloseGraph(tab)), false)
            .name("Close tab")
            .style(theme::flat);
        stack![open, container(close).align_right(Fill).center_y(Fill)].into()
    }

    /// Name and saved state of the active document, for the status bar.
    pub(super) fn document_state(&self) -> Element<'_, Message> {
        let Some(document) = self.workspace.document() else {
            return space::horizontal().width(0).into();
        };
        let (state, color) = if self.files.is_saving(document.key()) {
            ("Saving…", theme::colors().muted)
        } else if document.is_dirty() {
            ("Modified", theme::colors().accent)
        } else if document.binding().is_some() {
            ("Saved", theme::colors().green)
        } else {
            ("Not saved to a file", theme::colors().muted)
        };
        row![
            text(document.name()).size(11),
            text(state).size(11).color(color)
        ]
        .spacing(6)
        .into()
    }
}
