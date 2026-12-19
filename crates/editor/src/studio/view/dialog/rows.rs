//! What the rows of a spreadsheet would do to a table, before they do.

use super::{Buttons, LIST_HEIGHT, card, message_text};
use crate::studio::Message;
use crate::studio::contents::Sheet;
use crate::studio::files::Control;
use crate::theme;
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill};

pub(super) fn sheet(sheet: &Sheet, buttons: Buttons) -> Element<'_, Message> {
    let colors = theme::colors();
    let mut body = column![text(&*sheet.table).size(13).color(colors.accent)].spacing(12);
    if !sheet.faults.is_empty() {
        let mut list = column![].spacing(4);
        for held in &sheet.faults {
            let place = ["Row ", &held.row.to_string()].concat();
            list = list.push(
                row![
                    text(place).size(12).width(64),
                    text(&*held.column).size(12).width(120),
                    text(held.fault.message()).size(12).width(Fill),
                ]
                .spacing(8),
            );
        }
        body = body
            .push(message_text(
                "Nothing was applied. Correct these cells in the spreadsheet and choose it again.",
            ))
            .push(container(scrollable(list).width(Fill)).max_height(LIST_HEIGHT));
    } else if let Some(why) = sheet.refused {
        body = body.push(message_text(why));
    } else {
        let mut counts = column![].spacing(4);
        for (what, count) in [
            ("Rows added", sheet.added),
            ("Rows changed", sheet.changed),
            ("Rows removed, which the file does not have", sheet.removed),
        ] {
            counts = counts.push(
                row![
                    text(what).size(13),
                    space::horizontal(),
                    text(count).size(13).color(colors.accent),
                ]
                .width(320),
            );
        }
        body = body
            .push(message_text(
                "The rows of the file take the place of the ones in the table. It is one step in history, so Ctrl+Z restores them.",
            ))
            .push(counts);
    }
    let mut actions = row![space::horizontal()].spacing(8);
    if sheet.plan.is_some() {
        actions = actions
            .push(buttons.secondary("Cancel", Control::Cancel))
            .push(buttons.secondary("Import rows", Control::Confirm));
    } else {
        actions = actions.push(buttons.secondary("Close", Control::Cancel));
    }
    card("Import rows", body.push(actions))
}
