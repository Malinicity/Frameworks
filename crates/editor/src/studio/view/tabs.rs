//! Open graph tabs and the saved state of their documents.

use super::{Icon, chip, icon_action};
use crate::access::button;
use crate::studio::{GraphTab, Message, Studio};
use crate::theme;
use iced::widget::{row, scrollable, space, text};
use iced::{Element, Fill};

impl Studio {
    pub(super) fn tab_strip(&self) -> Element<'_, Message> {
        let mut tabs: iced::widget::Row<'_, Message> =
            row![].spacing(3).align_y(iced::alignment::Vertical::Center);
        let several = self.workspace.documents().len() > 1;
        for tab in self.workspace.tabs() {
            tabs = tabs.push(self.tab(*tab, several));
        }
        let add: Element<'_, Message> = icon_action(Icon::Plus, "", None, false, false)
            .name("New tab")
            .into();
        tabs = tabs.push(add);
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
        row![
            button(content)
                .padding([5, 8])
                .style(theme::tab(active))
                .on_press(Message::OpenGraph(tab)),
            chip("×", Some(Message::CloseGraph(tab)), false)
                .name("Close tab")
                .style(theme::flat),
        ]
        .into()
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
