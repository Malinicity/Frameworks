//! The recent projects of Home: the filter, the rows and what each can do.

use super::{heading, hub, muted, press, primary};
use crate::studio::welcome::cards::Place;
use crate::studio::welcome::rows::Row;
use crate::studio::welcome::{Msg, Request};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, scrollable, text, text_input};
use iced::{Element, Fill};

const FILTER_ID: &str = "frameworks-recent-filter";

impl Studio {
    /// `scrolls` when the rows scroll on their own, under a fixed filter.
    pub(super) fn recent_projects(&self, scrolls: bool) -> Element<'_, Message> {
        let recents = self.hub.recents();
        let filter = text_input("Filter by name or path", recents.filter())
            .id(FILTER_ID)
            .on_input(|typed| hub(Msg::Filter(typed)))
            .size(13)
            .padding(6);
        let filter = crate::access::field("Filter recent projects", filter);
        let mut body = column![].spacing(8);
        if let Some(why) = recents.refused() {
            body = body.push(text(why.message()).size(12).color(theme::colors().red));
            if why.resettable() {
                let reset = (!recents.writing()).then(|| hub(Msg::ResetList));
                body = body.push(press("Reset Recent Projects List", reset));
            }
        } else if !recents.is_kept() {
            body = body.push(muted(
                "Recent projects are not kept without a user state folder.",
            ));
        } else if recents.list().is_none() {
            body = body.push(muted("Loading…"));
        } else if recents.rows().is_empty() {
            body = body.push(muted(if recents.filter().is_empty() {
                "No recent projects yet."
            } else {
                "No project matches the filter."
            }));
        }
        for held in recents.rows() {
            body = body.push(project_row(held, recents.writing()));
        }
        let body: Element<'_, Message> = if scrolls {
            scrollable(body.width(Fill)).height(Fill).into()
        } else {
            body.into()
        };
        column![heading("Recent Projects"), filter, body]
            .spacing(10)
            .into()
    }
}

/// One project. Changes of the list wait while it is being written.
fn project_row(held: &Row, writing: bool) -> Element<'_, Message> {
    let colors = theme::colors();
    let tint = match held.place() {
        Some(Place::Folder) => colors.green,
        Some(Place::Missing | Place::Denied) => colors.red,
        Some(Place::Unknown) | None => colors.muted,
    };
    let mut title = row![text(held.title()).size(13).width(Fill)].spacing(8);
    if held.pinned() {
        title = title.push(text("Pinned").size(11).color(colors.accent));
    }
    let title = title.push(text(held.state()).size(11).color(tint));
    let root = || held.root().to_path_buf();
    let change = |message| (!writing).then(|| hub(message));
    let open = hub(Msg::Ask(Request::OpenFolder(root())));
    let pin = if held.pinned() { "Unpin" } else { "Pin" };
    let names = held.names();
    let mut actions = row![
        primary("Open", Some(open)).name(&names.open),
        press(pin, change(Msg::Pin(root(), !held.pinned()))).name(&names.pin),
        press("Remove", change(Msg::Forget(root()))).name(&names.remove),
    ]
    .spacing(6);
    if held.missing() {
        let locate = change(Msg::Locate(Some(root())));
        actions = actions.push(press("Locate…", locate).name(&names.locate));
    }
    let content = column![
        title,
        muted(held.path()).size(11).wrapping(text::Wrapping::Glyph),
        muted(held.details()).size(11),
        actions.wrap(),
    ]
    .spacing(5);
    container(content)
        .padding(10)
        .width(Fill)
        .style(theme::panel)
        .into()
}
