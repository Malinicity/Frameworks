//! What the panels of a widget and of a state machine are made of: fields that
//! are typed in, toggles, and lists of choices that open under their buttons.
//! Each is reached by the keyboard.

use crate::access::button;
use crate::studio::Message;
use crate::theme;
use crate::uniform::uniform;
use iced::Element;
use iced::widget::{checkbox, column, text, text_input};

/// One entry of a list of choices.
pub(super) struct Offer {
    pub name: String,
    pub chosen: bool,
    pub take: Message,
}

pub(super) fn muted<'a>(
    content: impl iced::widget::text::IntoFragment<'a>,
) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

/// The choices of an open list, each a button of one size.
pub(super) fn offers<'a>(offers: Vec<Offer>) -> Element<'a, Message> {
    let entries = offers.into_iter().map(|offer| {
        let style = if offer.chosen {
            theme::selected
        } else {
            theme::control
        };
        button(text(offer.name).size(12).center())
            .padding([3, 7])
            .style(style)
            .on_press(offer.take)
    });
    uniform(entries).spacing(4.0).into()
}

/// A button that says what is chosen and, pressed, offers the rest under it.
pub(super) fn choice<'a>(
    open: bool,
    press: Message,
    (label, now): (&str, &str),
    entries: impl FnOnce() -> Vec<Offer>,
) -> Element<'a, Message> {
    let mark = if open { "  ▴" } else { "  ▾" };
    let face = [label, ": ", now, mark].concat();
    let face = button(text(face).size(12))
        .padding([4, 8])
        .style(theme::control)
        .on_press(press);
    let mut choice = column![Element::from(face)].spacing(4);
    if open {
        choice = choice.push(offers(entries()));
    }
    choice.into()
}

/// A field shown under `label` and named `name` for whoever cannot see what is
/// above it.
pub(super) fn input<'a>(
    (label, name): (&'static str, &'static str),
    shown: &str,
    width: u32,
    typed: impl Fn(String) -> Message + 'a,
    submit: Message,
) -> Element<'a, Message> {
    let input = text_input(label, shown)
        .on_input(typed)
        .on_submit(submit)
        .padding([4, 8])
        .size(12)
        .width(width);
    column![muted(label), crate::access::field(name, input)]
        .spacing(2)
        .into()
}

pub(super) fn toggle<'a>(
    name: &'static str,
    now: bool,
    change: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let taken = Some(change(!now));
    let shown = checkbox(now)
        .label(name)
        .size(14)
        .text_size(11)
        .on_toggle(change);
    crate::access::check(name, now, taken, shown)
}
