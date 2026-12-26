//! The list of the commands of the menus, found by typing.

use super::{Bar, NARROW, card, closes, file};
use crate::access::{button, field};
use crate::studio::files::{Action, COMMANDS_ID};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, row, scrollable, text, text_input};
use iced::{Element, Fill};

/// The columns of the menu a command is in and of its keys.
const MENU_WIDTH: u32 = 90;
const KEYS_WIDTH: u32 = 130;

pub(super) fn palette<'a>(studio: &'a Studio, query: &'a str) -> Element<'a, Message> {
    let typed = field(
        "Search commands",
        text_input("Search commands", query)
            .id(COMMANDS_ID)
            .on_input(|text| file(Action::Commands(text)))
            .on_submit(file(Action::Submit))
            .padding([6, 8])
            .size(13),
    );
    let mut list = column![].spacing(1);
    for held in studio.commands(query) {
        let line = row![
            text(held.label).size(13).width(Fill),
            text(held.menu)
                .size(11)
                .color(theme::colors().muted)
                .width(MENU_WIDTH),
            text(crate::studio::bindings::shown(held.command))
                .size(11)
                .color(theme::colors().muted)
                .width(KEYS_WIDTH)
                .align_x(iced::Right),
        ]
        .spacing(8)
        .align_y(iced::alignment::Vertical::Center);
        list = list.push(
            button(line)
                .name(held.label)
                .padding([4, 8])
                .width(Fill)
                .style(theme::flat)
                .on_press(file(Action::Pick(held.command))),
        );
    }
    let body = column![typed, scrollable(list).height(super::LIST_HEIGHT)].spacing(8);
    card("Command Palette", closes(), body, Bar::default(), NARROW)
}
