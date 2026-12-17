//! The dock page that searches every graph of every open document.

use super::dock::{scroll, visible_rows};
use crate::studio::navigate::{Nav, QUERY_ID};
use crate::studio::view::flat;
use crate::studio::{DOCK_SCROLL_ID, DockTab, Message, Studio};
use crate::theme;
use iced::widget::{column, container, scrollable, space, text, text_input};
use iced::{Element, Fill};

const ROW: u32 = 30;

impl Studio {
    pub(in crate::studio) fn search_results(&self) -> Element<'_, Message> {
        let field = text_input(
            "Nodes, pins and comments in every open graph",
            self.search_query(),
        )
        .id(QUERY_ID)
        .on_input(|query| Message::Nav(Nav::Query(query)))
        .size(13)
        .padding(6);
        let hits = self.search_hits();
        let mut entries = column![];
        if hits.is_empty() && !self.search_query().trim().is_empty() {
            let none = text("Nothing in the open graphs matches.").size(12);
            entries = entries.push(none.color(theme::colors().muted));
        }
        let range = visible_rows(hits.len(), self.dock_scroll, ROW);
        if range.start > 0 {
            entries = entries.push(space::vertical().height((range.start as u32 * ROW) as f32));
        }
        let shown = hits.iter().enumerate().skip(range.start).take(range.len());
        for (index, hit) in shown {
            let reveal = Message::Nav(Nav::Reveal(index));
            let entry = flat(hit.label.as_str(), Some(reveal), false).width(Fill);
            entries = entries.push(container(entry.clip(true)).height(ROW as f32));
        }
        if range.end < hits.len() {
            let below = (hits.len() - range.end) as u32 * ROW;
            entries = entries.push(space::vertical().height(below as f32));
        }
        let list = scrollable(entries)
            .id(DOCK_SCROLL_ID)
            .on_scroll(scroll(DockTab::Search, self.workspace.active))
            .height(Fill)
            .width(Fill);
        let field = crate::access::field("Search in open graphs", field);
        column![field, list].spacing(6).padding([6, 10]).into()
    }
}
