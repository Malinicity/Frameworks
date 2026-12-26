mod dialog;
mod footer;
pub(in crate::studio) mod frame;
pub(super) mod panels;
mod parked;
mod safe;
mod tabs;
#[cfg(test)]
mod tests;
mod workspace;
mod zoom;

use super::welcome::{Screen, Shown, Step};
use super::{Menu, Message, Studio, keys};
use crate::access::{button, reachable};
use crate::graph::CameraAction;
use crate::{icons::Icon, theme};
use iced::widget::{column, container, mouse_area, row, space, text};
use iced::{Element, Fill};

pub(super) const TITLE_HEIGHT: u32 = 39;

pub(in crate::studio) use dialog::{environment, proposed, reopen};
pub(in crate::studio) use footer::FOOT_HEIGHT;

pub(super) fn flat<'a>(
    label: impl text::IntoFragment<'a>,
    message: Option<Message>,
    active: bool,
) -> crate::access::Button<'a> {
    button(text(label).size(13))
        .padding([5, 8])
        .style(if active { theme::selected } else { theme::flat })
        .on_press_maybe(message)
}

pub(super) fn action<'a>(label: &'a str, message: Option<Message>) -> crate::access::Button<'a> {
    button(text(label).size(13))
        .padding([5, 8])
        .style(theme::control)
        .on_press_maybe(message)
}

/// The button that takes what a panel holds forward.
pub(super) fn proceed<'a>(label: &'a str, message: Option<Message>) -> crate::access::Button<'a> {
    action(label, message).style(theme::primary)
}

pub(super) fn icon_action(
    icon: Icon,
    label: &'static str,
    message: Option<Message>,
    active: bool,
    bordered: bool,
) -> crate::access::Button<'static> {
    let color = if message.is_none() {
        theme::colors().muted.scale_alpha(0.45)
    } else if active {
        theme::colors().accent
    } else {
        theme::colors().text
    };
    let mut content = row![icon.view(color)]
        .spacing(7)
        .align_y(iced::alignment::Vertical::Center);
    if !label.is_empty() {
        content = content.push(text(label).size(13));
    }
    let style: fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style =
        if active {
            theme::selected
        } else if bordered {
            theme::control
        } else {
            theme::flat
        };
    button(content)
        .padding([5, 8])
        .style(style)
        .on_press_maybe(message)
}

pub(super) fn line() -> Element<'static, Message> {
    container(space::horizontal())
        .height(1)
        .style(theme::divider)
        .into()
}

fn dismiss_area<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    mouse_area(content)
        .on_press(Message::DismissPopup)
        .on_right_press(Message::DismissPopup)
        .on_middle_press(Message::DismissPopup)
        .into()
}

impl Studio {
    fn popup_open(&self) -> bool {
        self.menu.is_some()
            || self.context.is_some()
            || self.offer.is_some()
            || self.given.as_ref().is_some_and(super::given::Open::floats)
    }

    fn zoom_button(&self) -> crate::access::Button<'_> {
        button(zoom::Readout(&self.zoom))
            .name("Reset zoom")
            .padding([4, 5])
            .style(theme::flat)
            .on_press(Message::Camera(CameraAction::Reset))
    }

    fn titlebar(&self) -> Element<'_, Message> {
        let mut bar = row![
            container(
                row![
                    Icon::Cube.view(theme::colors().accent),
                    text("Frameworks").size(15),
                    text("|").size(12).color(theme::colors().muted),
                    text(self.project_name())
                        .size(12)
                        .color(theme::colors().muted),
                ]
                .spacing(7)
                .align_y(iced::alignment::Vertical::Center)
            )
            .width(200),
        ]
        .align_y(iced::alignment::Vertical::Center);
        for menu in Menu::ALL {
            bar = bar.push(
                flat(
                    menu.label(),
                    Some(Message::Menu(menu)),
                    self.menu == Some(menu),
                )
                .width(menu.width()),
            );
        }
        bar = bar
            .push(space::horizontal())
            .push(text("NATIVE EDITOR").size(10).color(theme::colors().accent));
        container(bar)
            .padding([0, 10])
            .height(TITLE_HEIGHT - 1)
            .width(Fill)
            .align_y(iced::alignment::Vertical::Center)
            .style(|_| theme::surface(theme::colors().title))
            .into()
    }

    /// The body of the screen in front, with any dialog over it. A dialog is
    /// drawn over the hub as over the Workspace.
    pub(super) fn view(&self) -> Element<'_, Message> {
        let screen = self.hub.screen();
        let hub = matches!(screen, Screen::Welcome(_));
        let home =
            screen == Screen::Welcome(Step::Home) && matches!(self.hub.shown(), Shown::Nothing);
        // A step is a dialog over Home, which stays in sight; only the form of
        // a new project takes its place.
        let form = screen == Screen::Welcome(Step::New);
        // One slot each, so that what is out of sight keeps its state. An
        // empty slot is not `void`, or the stack would leave it out.
        let window = parked::kept(self.editor_window(), !hub);
        let front = match hub {
            true if home || form => parked::kept(self.home_view(), home),
            true => parked::behind(self.home_view()),
            false => space().into(),
        };
        let step = match screen {
            Screen::Welcome(step) if !home => self.step_view(step),
            _ => space().into(),
        };
        let dialog = match reachable(|| self.dialog()) {
            Some(dialog) => Element::from(container(dialog).id(keys::MODAL_ID)),
            None => space().into(),
        };
        iced::widget::stack![window, front, step, dialog].into()
    }

    /// The Workspace under its title bar, with whatever floats over it.
    fn editor_window(&self) -> Element<'_, Message> {
        let overlay: Element<'_, Message> = match self.menu {
            Some(menu) => self.menu_panel(menu),
            None => match self.context {
                Some(request) => self.context_panel(request, TITLE_HEIGHT as f32),
                None if self.given.is_some() => self.given_panel(TITLE_HEIGHT as f32),
                None => self.offer_panel(TITLE_HEIGHT as f32),
            },
        };
        let body = column![
            self.safe_bar(),
            self.workspace_body(),
            line(),
            self.footer()
        ]
        .width(Fill)
        .height(Fill);
        let popup_open = self.popup_open();
        let backdrop: Element<'_, Message> = if popup_open {
            dismiss_area(space::horizontal().height(Fill).into())
        } else {
            space::horizontal().height(0).into()
        };
        let titlebar = if popup_open {
            dismiss_area(self.titlebar())
        } else {
            self.titlebar()
        };
        column![
            titlebar,
            line(),
            iced::widget::stack![body, backdrop, overlay].height(Fill),
        ]
        .width(Fill)
        .height(Fill)
        .into()
    }
}
