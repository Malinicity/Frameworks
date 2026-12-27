//! The recent projects of Home: the filter, the tiles and the menu of each.

use super::{hub, muted, press, veiled};
use crate::access::button;
use crate::studio::welcome::cards::Place;
use crate::studio::welcome::rows::Row;
use crate::studio::welcome::{Msg, Request};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::text_input;
use iced::widget::{column, container, mouse_area, opaque, row, scrollable, space, stack, text};
use iced::{Element, Fill};

const FILTER_ID: &str = "frameworks-recent-filter";
const TILE: u32 = 210;
const THUMB: u32 = 90;
const MENU: u32 = 130;

/// What a tile shows besides what its row says.
#[derive(Clone, Copy)]
struct Marks {
    selected: bool,
    startup: bool,
    menu: bool,
    /// The list is being written, and its changes wait.
    writing: bool,
}

impl Studio {
    /// The filter stays in view over the tiles, which scroll.
    pub(super) fn recent_projects(&self) -> Element<'_, Message> {
        let recents = self.hub.recents();
        let open = recents.menu();
        let filter = text_input("Filter by name or path", recents.filter())
            .id(FILTER_ID)
            .on_input(|typed| hub(Msg::Filter(typed)))
            .size(13)
            .padding(6);
        let filter = crate::access::field("Filter recent projects", filter);
        let mut head = column![veiled(filter, open.is_some())].spacing(10);
        if let Some(again) = self.hub.reinspect() {
            head = head.push(self.awaited_catalog(again));
        }
        if let Some(why) = recents.refused() {
            head = head.push(text(why.message()).size(12).color(theme::colors().red));
            if why.resettable() {
                let reset = (!recents.writing()).then(|| hub(Msg::ResetList));
                head = head.push(press("Reset Recent Projects List", reset));
            }
        } else if !recents.is_kept() {
            head = head.push(muted(
                "Recent projects are not kept without a user state folder.",
            ));
        } else if recents.list().is_none() {
            head = head.push(muted("Loading…"));
        } else if recents.rows().is_empty() {
            head = head.push(muted(if recents.filter().is_empty() {
                "No recent projects yet."
            } else {
                "No project matches the filter."
            }));
        }
        let chosen = recents.selected().map(Row::root);
        let startup = self.startup_project();
        let tiles = recents.rows().iter().map(|held| {
            let marks = Marks {
                selected: chosen == Some(held.root()),
                startup: startup == Some(held.root()),
                menu: open == Some(held.root()),
                writing: recents.writing(),
            };
            tile(held, marks)
        });
        // The tallest tile sets the height of them all.
        let tiles = uniform(tiles).spacing(12.0);
        let mut page = mouse_area(
            column![head, scrollable(container(tiles).width(Fill)).height(Fill)]
                .spacing(12)
                .padding(16)
                .width(Fill)
                .height(Fill),
        );
        // A click on nothing closes the menu.
        if open.is_some() {
            let close = hub(Msg::TileMenu(None));
            page = page.on_press(close.clone()).on_right_press(close);
        }
        page.into()
    }
}

/// One project: choosing it, the button of its menu and the menu over it.
fn tile(held: &Row, marks: Marks) -> Element<'_, Message> {
    let root = || held.root().to_path_buf();
    let names = held.names();
    // A second click on the face opens the project. The area takes the pointer
    // and the button under it the keyboard.
    let open = hub(Msg::Ask(Request::OpenFolder(root())));
    let pointed = mouse_area(face(held, marks.startup))
        .on_press(hub(Msg::Pick(root())))
        .on_double_click(open);
    let face = button(pointed)
        .width(TILE)
        .padding(8)
        .style(if marks.selected {
            theme::selected
        } else {
            theme::control
        })
        .on_press(hub(Msg::Pick(root())))
        .name(&names.select);
    let toggled = (!marks.menu).then(root);
    let more = button(text("⋯").size(14))
        .padding([0, 7])
        .style(theme::control)
        .on_press(hub(Msg::TileMenu(toggled)))
        .name(&names.more);
    let more = container(more).padding(12).align_right(Fill);
    let menu: Element<'_, Message> = if marks.menu {
        container(opaque(menu(held, marks.writing)))
            .padding(8)
            .align_right(Fill)
            .align_bottom(Fill)
            .into()
    } else {
        space().into()
    };
    mouse_area(stack![face, more, menu])
        .on_right_press(hub(Msg::TileMenu(Some(root()))))
        .into()
}

fn face(held: &Row, startup: bool) -> Element<'_, Message> {
    let colors = theme::colors();
    let tint = match held.place() {
        Some(Place::Folder) => colors.green,
        Some(Place::Missing | Place::Denied) => colors.red,
        Some(Place::Unknown) | None => colors.muted,
    };
    let initial = if held.missing() { "?" } else { held.initial() };
    let thumb = container(text(initial).size(34).color(colors.muted))
        .center_x(Fill)
        .center_y(THUMB)
        .style(theme::category);
    let mut tags = row![text(held.state()).size(11).color(tint)].spacing(8);
    if startup {
        tags = tags.push(text("Startup").size(11).color(colors.accent));
    }
    if held.pinned() {
        tags = tags.push(text("Pinned").size(11).color(colors.accent));
    }
    column![
        thumb,
        tags.wrap(),
        text(held.title()).size(13).font(theme::strong()),
        muted(held.details()).size(11),
        muted(held.path()).size(11).wrapping(text::Wrapping::Glyph),
    ]
    .spacing(5)
    .width(Fill)
    .into()
}

/// Changes of the list wait while it is being written.
fn menu(held: &Row, writing: bool) -> Element<'_, Message> {
    let root = || held.root().to_path_buf();
    let change = |message| (!writing).then(|| hub(message));
    let names = held.names();
    let open = hub(Msg::Ask(Request::OpenFolder(root())));
    let pin = if held.pinned() { "Unpin" } else { "Pin" };
    let item = |label, message| {
        press(label, message)
            .width(Fill)
            .padding([4, 10])
            .style(theme::menu_row)
    };
    let mut items = column![
        item("Open", Some(open)).name(&names.open),
        item(pin, change(Msg::Pin(root(), !held.pinned()))).name(&names.pin),
        item("Remove", change(Msg::Forget(root()))).name(&names.remove),
    ];
    if held.missing() {
        let locate = change(Msg::Locate(Some(root())));
        items = items.push(item("Locate…", locate).name(&names.locate));
    }
    container(items)
        .width(MENU)
        .padding(4)
        .style(theme::popup)
        .into()
}
