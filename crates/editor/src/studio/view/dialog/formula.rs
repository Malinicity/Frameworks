//! Where a formula is typed.

use super::{card, file, primary, secondary};
use crate::studio::Message;
use crate::studio::files::{Action, FORMULA_ID};
use crate::theme;
use iced::Element;
use iced::widget::{column, row, space, text, text_input};

pub(super) fn formula<'a>(typed: &'a str, error: Option<&'static str>) -> Element<'a, Message> {
    let field = crate::access::field(
        "Formula",
        text_input("(health + armor) * 2", typed)
            .id(FORMULA_ID)
            .size(13)
            .padding(8)
            .on_input(|value| file(Action::Formula(value)))
            .on_submit(file(Action::Submit)),
    );
    let help = text("Numbers, variables and parameters with + - * / % and parentheses.")
        .size(11)
        .color(theme::colors().muted);
    let mut body = column![field, help].spacing(8);
    if let Some(error) = error {
        body = body.push(text(error).size(12).color(theme::colors().red));
    }
    let buttons = row![
        space::horizontal(),
        secondary("Cancel", Some(file(Action::Cancel))),
        primary("Add nodes", Some(file(Action::Submit))),
    ];
    card("Math expression", body.push(buttons.spacing(8)))
}
