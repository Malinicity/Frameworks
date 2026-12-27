//! The one frame of every dialog and entry window: a title bar that can close
//! it, the content, and one bar that answers it. Links and what discards stand
//! on the left of that bar; on the right the safe answer comes first and Cancel
//! or Close last.

use super::{chip, line};
use crate::studio::Message;
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{center, column, container, opaque, row, space, text};
use iced::{Alignment, Element, Fill};

/// A question or a short form.
pub(in crate::studio) const NARROW: u32 = 640;
/// A report, a tree or two columns.
pub(in crate::studio) const WIDE: u32 = 900;
/// The whole editor window, for two graphs side by side.
pub(in crate::studio) const FULL: u32 = u32::MAX;
const CLOSE_WIDTH: u32 = 28;
const NAMES: u32 = 170;

/// What the bar at the foot holds. An empty bar is not drawn.
#[derive(Default)]
pub(in crate::studio) struct Bar<'a> {
    pub left: Vec<Element<'a, Message>>,
    pub answers: Vec<Element<'a, Message>>,
}

/// `close` is what the button of the title bar sends; without it the window is
/// left only by one of its answers.
pub(in crate::studio) fn window<'a>(
    title: &'a str,
    close: Option<Message>,
    body: impl Into<Element<'a, Message>>,
    bar: Bar<'a>,
    width: u32,
) -> Element<'a, Message> {
    let body = container(body).padding(16).width(Fill);
    let mut content = column![title_bar(title, close), line(), body];
    if !bar.left.is_empty() || !bar.answers.is_empty() {
        content = content.push(line()).push(foot(bar));
    }
    container(content)
        .padding(1)
        .max_width(width)
        .style(theme::window)
        .into()
}

/// A window over a veil that takes the pointer from what is behind it.
pub(in crate::studio) fn modal<'a>(
    title: &'a str,
    window: Element<'a, Message>,
) -> Element<'a, Message> {
    let veiled = center(window).padding(12).style(theme::scrim);
    crate::access::dialog(title, opaque(veiled))
}

/// A bar that names the fields under it.
pub(in crate::studio) fn category(label: &str) -> Element<'_, Message> {
    container(text(label).size(13).font(theme::strong()))
        .padding([5, 10])
        .width(Fill)
        .style(theme::category)
        .into()
}

/// A name on the left and its value on the right.
pub(in crate::studio) fn field<'a>(
    label: &'a str,
    value: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let name = text(label)
        .size(13)
        .color(theme::colors().muted)
        .width(NAMES);
    row![name, container(value).width(Fill)]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

fn title_bar(title: &str, close: Option<Message>) -> Element<'_, Message> {
    let mut content = row![].align_y(Alignment::Center);
    if close.is_some() {
        content = content.push(space().width(CLOSE_WIDTH));
    }
    content = content
        .push(space::horizontal())
        .push(text(title).size(14))
        .push(space::horizontal());
    if let Some(close) = close {
        let button = chip("×", Some(close), false)
            .name("Close")
            .style(theme::flat);
        content = content.push(container(button).width(CLOSE_WIDTH));
    }
    container(content)
        .padding([6, 8])
        .width(Fill)
        .style(theme::window_title)
        .into()
}

/// Every button at the foot of a dialog is at least this wide, so those at its
/// two ends and those of one dialog and the next match.
pub(in crate::studio) const FOOT_BUTTON: f32 = 96.0;

fn foot(bar: Bar<'_>) -> Element<'_, Message> {
    let mut content = row![].spacing(10).align_y(Alignment::Center);
    if !bar.left.is_empty() {
        let left = uniform(bar.left).spacing(8.0).at_least(FOOT_BUTTON);
        content = content.push(left);
    }
    let answers = uniform(bar.answers).spacing(8.0).at_least(FOOT_BUTTON);
    container(content.push(container(answers).align_right(Fill)))
        .padding([12, 14])
        .width(Fill)
        .style(theme::window_foot)
        .into()
}
