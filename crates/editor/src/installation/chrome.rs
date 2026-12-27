//! What the installer and uninstaller windows share, in the editor's dark
//! theme, and their work away from the interface.

use crate::{caption, icons, theme};
use iced::futures::channel::mpsc;
use iced::widget::{Row, button, column, container, scrollable, text};
use iced::{Element, Fill, Task};

/// Run `work` on a thread of its own, which tells what happens as it goes.
pub(super) fn away<M: Send + 'static>(
    work: impl FnOnce(mpsc::UnboundedSender<M>) + Send + 'static,
    failed: M,
) -> Task<M> {
    let (send, receive) = mpsc::unbounded();
    let thread = std::thread::Builder::new().name(String::from("installer"));
    match thread.spawn(move || work(send)) {
        Ok(_thread) => Task::run(receive, |told| told),
        Err(_) => Task::done(failed),
    }
}

pub(super) fn action<'a, M: Clone + 'a>(
    label: &'a str,
    message: Option<M>,
    chief: bool,
) -> Element<'a, M> {
    let style = if chief {
        theme::primary
    } else {
        theme::control
    };
    button(text(label).size(13))
        .padding([7, 18])
        .style(style)
        .on_press_maybe(message)
        .into()
}

/// A long text in a box that scrolls.
pub(super) fn sheet<'a, M: 'a>(content: String) -> Element<'a, M> {
    let held = text(content).size(12).font(iced::Font::MONOSPACE);
    container(scrollable(container(held).padding(10).width(Fill)).anchor_bottom())
        .style(theme::well)
        .width(Fill)
        .height(Fill)
        .into()
}

/// The same box, shown from its start.
pub(super) fn pages<'a, M: 'a>(content: String) -> Element<'a, M> {
    let held = text(content).size(13);
    container(scrollable(container(held).padding(10).width(Fill)))
        .style(theme::well)
        .width(Fill)
        .height(Fill)
        .into()
}

pub(super) fn page<'a, M: 'a>(
    title: &'a str,
    body: Element<'a, M>,
    foot: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut actions = Row::new().spacing(10);
    for action in foot {
        actions = actions.push(action);
    }
    let held = column![
        text(title).size(20).font(theme::strong()),
        container(body).height(Fill),
        container(actions).align_right(Fill),
    ]
    .spacing(14)
    .padding(20);
    container(held)
        .style(theme::window)
        .width(Fill)
        .height(Fill)
        .into()
}

/// A page of an installer window under the application's bar.
pub(super) fn framed<'a, M: Clone + 'static>(
    title: &'a str,
    page: Element<'a, M>,
    on: fn(caption::Action) -> M,
) -> Element<'a, M> {
    caption::framed(title, page, on, |action, _, glyph| {
        button(glyph)
            .padding(0)
            .width(caption::BUTTON)
            .height(caption::HEIGHT)
            .style(caption::style(action))
            .on_press(on(action))
            .into()
    })
}

/// The settings of an installer window.
pub(super) fn window() -> iced::window::Settings {
    iced::window::Settings {
        // The bar the application draws comes above the page.
        size: iced::Size::new(720.0, 520.0 + caption::HEIGHT as f32),
        decorations: false,
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: String::from("frameworks"),
            ..Default::default()
        },
        exit_on_close_request: false,
        icon: icons::window_icon(theme::colors().accent),
        ..iced::window::Settings::default()
    }
}
