mod panels;

use super::menu::Command;
use super::{Menu, Message, Studio};
use crate::graph::{CameraAction, GraphView};
use crate::{icons::Icon, theme};
use iced::widget::{button, column, container, row, space, text};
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

pub(super) fn action<'a>(label: &'a str, message: Option<Message>) -> iced::widget::Button<'a, Message> {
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
    let mut content = row![icon.view(color)].spacing(7).align_y(iced::alignment::Vertical::Center);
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
    button(content).padding([5, 8]).style(style).on_press_maybe(message)
}

pub(super) fn line() -> Element<'static, Message> {
    container(space::horizontal()).height(1).style(theme::divider).into()
}

fn separator() -> Element<'static, Message> {
    container(space::vertical()).width(1).height(24).style(theme::divider).into()
}

impl Studio {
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
            icon_action(Icon::Check, "Validate", Command::Validate.message(self), false, true),
            text("Build:").size(12).color(theme::MUTED),
            action("Debug  ▾", None).width(108),
            icon_action(Icon::Play, "Run", None, false, true),
            icon_action(Icon::Stop, "Stop", None, false, true),
            space::horizontal(),
            icon_action(Icon::Search, "", Command::Palette.message(self), false, false),
            separator(),
            text("●").color(theme::RED).size(11),
            text("Godot 4.8 (Disconnected)").size(12),
        ].spacing(6).align_y(iced::alignment::Vertical::Center);
        container(toolbar)
            .padding([0, 10])
            .height(TOOLBAR_HEIGHT)
            .align_y(iced::alignment::Vertical::Center)
            .width(Fill)
            .style(|_| theme::surface(theme::SHELL))
            .into()
    }

    fn titlebar(&self) -> Element<'_, Message> {
        let mut bar = row![
            container(row![
                Icon::Cube.view(theme::ACCENT),
                text("Frameworks").size(15),
                text("| Arhalies").size(12).color(theme::MUTED),
            ].spacing(7).align_y(iced::alignment::Vertical::Center)).width(200),
        ].align_y(iced::alignment::Vertical::Center);
        for menu in Menu::ALL {
            bar = bar.push(
                flat(menu.label(), Some(Message::Menu(menu)), self.menu == Some(menu))
                    .width(menu.width()),
            );
        }
        bar = bar.push(space::horizontal());
        container(bar)
            .padding([0, 10])
            .height(TITLE_HEIGHT)
            .width(Fill)
            .align_y(iced::alignment::Vertical::Center)
            .style(|_| theme::surface(theme::TITLE))
            .into()
    }

    fn central(&self) -> Element<'_, Message> {
        let tabs = row![
            icon_action(Icon::Graph, "Event Graph", Some(Message::Camera(CameraAction::FrameAll)), true, false),
            icon_action(Icon::Plus, "", None, false, false),
            space::horizontal(),
        ].spacing(3).align_y(iced::alignment::Vertical::Center);
        let crumbs = row![
            flat("‹", None, false),
            flat("›", None, false),
            text("Arhalies  /  Character  /").size(12).color(theme::MUTED),
            text("Event Graph").size(12),
            space::horizontal(),
            icon_action(Icon::Frame, "", Command::Focus.message(self), !self.explorer && !self.inspector, false),
            icon_action(Icon::Frame, "Frame", Command::Camera(CameraAction::FrameAll).message(self), false, false),
            icon_action(Icon::Grid, "", Command::Minimap.message(self), self.minimap, false),
            icon_action(Icon::Minus, "", Command::Camera(CameraAction::ZoomOut).message(self), false, false),
            flat("Reset", Command::Camera(CameraAction::Reset).message(self), false),
            icon_action(Icon::Plus, "", Command::Camera(CameraAction::ZoomIn).message(self), false, false),
        ].spacing(3).align_y(iced::alignment::Vertical::Center);
        let graph: Element<'_, Message> = GraphView {
            graph: self.session.graph(),
            revision: self.session.revision(),
            selected: self.selected,
            camera: self.camera,
            minimap: self.minimap,
        }.into();
        let mut central = column![
            container(tabs).padding([0, 6]).height(TAB_HEIGHT).align_y(iced::alignment::Vertical::Center).style(|_| theme::surface(theme::PANEL)),
            line(),
            container(crumbs).padding([0, 6]).height(CRUMB_HEIGHT).align_y(iced::alignment::Vertical::Center).style(|_| theme::surface(theme::DOCK)),
            line(),
            graph,
        ].width(Fill).height(Fill);
        if self.diagnostics {
            central = central.push(line()).push(self.bottom());
        }
        central.into()
    }

    pub(super) fn view(&self) -> Element<'_, Message> {
        let mut workspace = row![].height(Fill);
        if self.explorer {
            workspace = workspace.push(self.project()).push(
                container(space::vertical()).width(5).style(theme::divider),
            );
        }
        workspace = workspace.push(self.central());
        if self.inspector {
            workspace = workspace.push(
                container(space::vertical()).width(5).style(theme::divider),
            ).push(self.details());
        }
        let main = column![self.toolbar(), line(), workspace].height(Fill);
        let overlay: Element<'_, Message> = match self.menu {
            Some(menu) => self.menu_panel(menu),
            None => space::horizontal().height(0).into(),
        };
        let footer = row![
            text("●").size(10).color(theme::RED),
            text("Project: Arhalies").size(11),
            text("│").size(11).color(theme::MUTED),
            text("Profile: Debug").size(11),
            text("│").size(11).color(theme::MUTED),
            text("Target: Godot 4.8").size(11),
            space::horizontal(),
            text(self.status).size(11).color(theme::MUTED),
            text("Rust  │  Iced 0.14").size(11),
        ].spacing(9).align_y(iced::alignment::Vertical::Center);
        column![
            self.titlebar(),
            line(),
            iced::widget::stack![main, overlay].height(Fill),
            line(),
            container(footer).padding([0, 10]).height(FOOT_HEIGHT).align_y(iced::alignment::Vertical::Center).style(|_| theme::surface(theme::TITLE)),
        ].width(Fill).height(Fill).into()
    }
}
