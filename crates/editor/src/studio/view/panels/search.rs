//! The dock page that looks through the documents of the project.

use super::dock::{scroll, visible_rows};
use super::findings::result_row;
use crate::studio::navigate::{Marking, Nav, QUERY_ID, Which};
use crate::studio::view::chip;
use crate::studio::{DOCK_SCROLL_ID, DockTab, Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};

use crate::studio::SEARCH_ROW as ROW;

/// The buttons of a bookmark take this width in every row, whatever its first
/// one says, so that the rows keep their columns.
const MARKS: u32 = 360;

impl Studio {
    pub(in crate::studio) fn search_results(&self) -> Element<'_, Message> {
        let field = text_input(
            "Declarations, nodes, pins and comments of the project",
            self.search_query(),
        )
        .id(QUERY_ID)
        .on_input(|query| Message::Nav(Nav::Query(query)))
        .on_submit(Message::Nav(Nav::Enter))
        .size(13)
        .padding(6);
        let hits = self.search_hits();
        let muted = theme::colors().muted;
        let title = self.search_title();
        let none = hits.is_empty() && (title.is_some() || !self.search_query().trim().is_empty());
        let state = if self.is_reading() {
            Some("Reading the documents of the project…")
        } else {
            none.then_some("Nothing was found.")
        };
        let mut head = column![].spacing(2);
        head = head.push(title.map(|title| text(title).size(13)));
        head = head.push(state.map(|state| text(state).size(12).color(muted)));
        let unread = self.unread().iter();
        head = head.extend(unread.map(|why| {
            let red = theme::colors().red;
            text(why.as_str()).size(12).color(red).into()
        }));
        let mut entries = column![];
        let range = visible_rows(hits.len(), self.dock_scroll, ROW);
        if range.start > 0 {
            entries = entries.push(space::vertical().height((range.start as u32 * ROW) as f32));
        }
        let shown = hits.iter().enumerate().skip(range.start).take(range.len());
        for (index, hit) in shown {
            let reveal = hit.place.map(|_| Message::Nav(Nav::Reveal(index)));
            let entry = result_row(hit.label.as_str(), reveal, self.is_chosen(index));
            let mut line = row![entry].spacing(6);
            if let Some(which) = self.bookmark_at(index) {
                let asks = |act: fn(Which) -> Marking| {
                    let message = Message::Nav(Nav::Mark(act(which)));
                    which.can_change().then_some(message)
                };
                let share = if which.shared {
                    "Make personal"
                } else {
                    "Share"
                };
                let marks = uniform([
                    chip(share, asks(Marking::Share), false),
                    chip("Rename", asks(Marking::Rename), false),
                    chip("Remove", asks(Marking::Remove), false),
                ]);
                line = line.push(container(marks.fill()).width(MARKS));
            }
            entries = entries.push(container(line).height(ROW as f32));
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
        let field = crate::access::field("Search in the project", field);
        column![field, head, list]
            .spacing(6)
            .padding([6, 10])
            .into()
    }
}
