mod panels;
mod zoom;

use super::menu::Command;
use super::{GraphTab, Menu, Message, Studio};
use crate::graph::{CameraAction, GraphView};
use crate::{icons::Icon, theme};
use iced::widget::{button, column, container, mouse_area, row, space, text};
use iced::{Element, Fill};

const TITLE_HEIGHT: u32 = 39;
const TOOLBAR_HEIGHT: u32 = 46;
const TAB_HEIGHT: u32 = 35;
const CRUMB_HEIGHT: u32 = 38;
const FOOT_HEIGHT: u32 = 28;

pub(super) fn flat<'a>(
    label: &'a str,
    message: Option<Message>,
    active: bool,
) -> iced::widget::Button<'a, Message> {
    button(text(label).size(13))
        .padding([5, 8])
        .style(if active { theme::selected } else { theme::flat })
        .on_press_maybe(message)
}

pub(super) fn action<'a>(
    label: &'a str,
    message: Option<Message>,
) -> iced::widget::Button<'a, Message> {
    button(text(label).size(13))
        .padding([5, 8])
        .style(theme::control)
        .on_press_maybe(message)
}

pub(super) fn icon_action(
    icon: Icon,
    label: &'static str,
    message: Option<Message>,
    active: bool,
    bordered: bool,
) -> iced::widget::Button<'static, Message> {
    let color = if message.is_none() {
        theme::MUTED.scale_alpha(0.45)
    } else if active {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    let mut content = row![icon.view(color)]
        .spacing(7)
        .align_y(iced::alignment::Vertical::Center);
    if !label.is_empty() {
        content = content.push(text(label).size(13));
    }
    let style: fn(&iced::Theme, button::Status) -> button::Style = if active {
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

fn separator() -> Element<'static, Message> {
    container(space::vertical())
        .width(1)
        .height(24)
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
    fn zoom_button(&self) -> iced::widget::Button<'_, Message> {
        button(zoom::Readout(&self.zoom))
            .padding([4, 5])
            .style(theme::flat)
            .on_press(Message::Camera(CameraAction::Reset))
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let toolbar = row![
            icon_action(Icon::File, "", None, false, true),
            icon_action(Icon::Folder, "", None, false, true),
            icon_action(Icon::Save, "Save", None, false, true),
            text("Ctrl+S").size(11).color(theme::MUTED),
            separator(),
            icon_action(Icon::Undo, "", Command::Undo.message(self), false, false),
            icon_action(Icon::Redo, "", Command::Redo.message(self), false, false),
            separator(),
            icon_action(
                Icon::Check,
                "Validate",
                Command::Validate.message(self),
                false,
                true
            ),
            text("Build:").size(12).color(theme::MUTED),
            action("Debug  ▾", None).width(108),
            icon_action(Icon::Play, "Run", None, false, true),
            icon_action(Icon::Stop, "Stop", None, false, true),
            space::horizontal(),
            icon_action(
                Icon::Search,
                "",
                Command::Palette.message(self),
                false,
                false
            ),
            separator(),
            text("●").color(theme::RED).size(11),
            text("Godot 4.8 (Disconnected)").size(12),
        ]
        .spacing(6)
        .align_y(iced::alignment::Vertical::Center);
        container(toolbar)
            .padding([0, 10])
            .height(TOOLBAR_HEIGHT - 1)
            .align_y(iced::alignment::Vertical::Center)
            .width(Fill)
            .style(|_| theme::surface(theme::SHELL))
            .into()
    }

    fn titlebar(&self) -> Element<'_, Message> {
        let mut bar = row![
            container(
                row![
                    Icon::Cube.view(theme::ACCENT),
                    text("Frameworks").size(15),
                    text("| Arhalies").size(12).color(theme::MUTED),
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
            .push(text("NATIVE EDITOR").size(10).color(theme::ACCENT));
        container(bar)
            .padding([0, 10])
            .height(TITLE_HEIGHT - 1)
            .width(Fill)
            .align_y(iced::alignment::Vertical::Center)
            .style(|_| theme::surface(theme::TITLE))
            .into()
    }

    fn central(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(3).align_y(iced::alignment::Vertical::Center);
        for tab in GraphTab::ALL {
            if self.workspace.opened & tab.bit() != 0 {
                let active = tab == self.workspace.active;
                tabs = tabs.push(
                    row![
                        icon_action(
                            Icon::Graph,
                            tab.label(),
                            Some(Message::OpenGraph(tab)),
                            active,
                            false
                        ),
                        flat("×", Some(Message::CloseGraph(tab)), false),
                    ]
                    .spacing(0),
                );
            }
        }
        tabs = tabs
            .push(icon_action(Icon::Plus, "", None, false, false))
            .push(space::horizontal());
        let crumbs = row![
            flat("‹", None, false),
            flat("›", None, false),
            text("Arhalies  /  Character  /")
                .size(12)
                .color(theme::MUTED),
            text(self.workspace.active.label()).size(12),
            space::horizontal(),
            icon_action(
                Icon::Frame,
                "",
                Command::Focus.message(self),
                !self.explorer && !self.inspector,
                false
            ),
            icon_action(
                Icon::Frame,
                "",
                Command::Camera(CameraAction::FrameAll).message(self),
                false,
                false
            ),
            icon_action(Icon::Grid, "", Some(Message::Snap), self.snap, false),
            icon_action(
                Icon::Minus,
                "",
                Command::Camera(CameraAction::ZoomOut).message(self),
                false,
                false
            ),
            self.zoom_button(),
            icon_action(
                Icon::Plus,
                "",
                Command::Camera(CameraAction::ZoomIn).message(self),
                false,
                false
            ),
        ]
        .spacing(3)
        .align_y(iced::alignment::Vertical::Center);
        let graph: Element<'_, Message> = GraphView {
            graph: self.session().graph(),
            tab: self.workspace.active,
            zoom: &self.zoom,
            snap: self.snap,
            revision: self.session().revision(),
            selected: &self.selection,
            selected_frame: self.selected_frame,
            camera: self.camera,
            minimap: self.minimap,
            popup_open: self.context.is_some() || self.menu.is_some(),
        }
        .into();
        let mut central = column![
            container(tabs)
                .padding([0, 6])
                .height(TAB_HEIGHT - 1)
                .align_y(iced::alignment::Vertical::Center)
                .style(|_| theme::surface(theme::TAB)),
            line(),
            container(crumbs)
                .padding([0, 6])
                .height(CRUMB_HEIGHT - 1)
                .align_y(iced::alignment::Vertical::Center)
                .style(|_| theme::surface(theme::DOCK)),
            line(),
            graph,
        ]
        .width(Fill)
        .height(Fill);
        if self.diagnostics {
            central = central
                .push(
                    container(space::horizontal())
                        .height(5)
                        .style(|_| theme::surface(theme::SPLIT)),
                )
                .push(self.bottom());
        }
        central.into()
    }

    pub(super) fn view(&self) -> Element<'_, Message> {
        // Stable child slots keep the canvas identity when side panels hide.
        let left: Element<'_, Message> = if self.explorer {
            row![
                self.project(),
                container(space::vertical())
                    .width(5)
                    .style(|_| theme::surface(theme::SPLIT))
            ]
            .height(Fill)
            .into()
        } else {
            space::horizontal().width(0).into()
        };
        let right: Element<'_, Message> = if self.inspector {
            row![
                container(space::vertical()).width(5).style(theme::divider),
                self.details()
            ]
            .height(Fill)
            .into()
        } else {
            space::horizontal().width(0).into()
        };
        let workspace = row![container(left), self.central(), container(right)].height(Fill);
        let main = column![self.toolbar(), line(), workspace].height(Fill);
        let overlay: Element<'_, Message> = match self.menu {
            Some(menu) => self.menu_panel(menu),
            None => match self.context {
                Some(request) => self.context_panel(request, TITLE_HEIGHT as f32),
                None => space::horizontal().height(0).into(),
            },
        };
        let footer = row![
            text("●").size(10).color(theme::RED),
            text("Project: Arhalies").size(11),
            text("Profile: Debug").size(11),
            text("│").size(11).color(theme::MUTED),
            text("Target: Godot 4.8").size(11),
            text("Not built").size(11).color(theme::MUTED),
            text("Rev").size(11),
            text(self.workspace.revision()).size(11),
            text(self.status).size(11).color(theme::MUTED).width(Fill),
            row![
                text(self.selection.len() + usize::from(self.selected_frame.is_some())).size(11),
                text(" selected").size(11)
            ],
            self.zoom_button(),
            flat("Iced 0.14", Some(Message::About), false),
        ]
        .spacing(9)
        .align_y(iced::alignment::Vertical::Center);
        let body = column![
            main,
            line(),
            container(footer)
                .padding([0, 10])
                .height(FOOT_HEIGHT - 1)
                .align_y(iced::alignment::Vertical::Center)
                .style(|_| theme::surface(theme::TITLE)),
        ]
        .width(Fill)
        .height(Fill);
        let popup_open = self.menu.is_some() || self.context.is_some();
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
