mod dialog;
pub(super) mod panels;
mod tabs;
mod zoom;

use super::build;
use super::files::FileCommand;
use super::menu::Command;
use super::navigate::Go;
use super::workspace::Document;
use super::{Menu, Message, Studio, keys};
use crate::access::{button, reachable};
use crate::graph::{CameraAction, GraphView};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, mouse_area, row, space, text};
use iced::{Element, Fill};

const TITLE_HEIGHT: u32 = 39;
const TOOLBAR_HEIGHT: u32 = 46;
const TAB_HEIGHT: u32 = 35;
const CRUMB_HEIGHT: u32 = 38;
const FOOT_HEIGHT: u32 = 28;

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

    fn toolbar(&self) -> Element<'_, Message> {
        let toolbar = row![
            icon_action(
                Icon::File,
                "",
                Command::File(FileCommand::New).message(self),
                false,
                true
            )
            .name("New document"),
            icon_action(
                Icon::Folder,
                "",
                Command::File(FileCommand::Open).message(self),
                false,
                true
            )
            .name("Open document"),
            icon_action(
                Icon::Save,
                "Save",
                Command::File(FileCommand::Save).message(self),
                false,
                true
            ),
            text("Ctrl+S").size(11).color(theme::colors().muted),
            separator(),
            icon_action(Icon::Undo, "", Command::Undo.message(self), false, false).name("Undo"),
            icon_action(Icon::Redo, "", Command::Redo.message(self), false, false).name("Redo"),
            separator(),
            icon_action(
                Icon::Check,
                "Validate",
                Command::Validate.message(self),
                false,
                true
            ),
            text("Build:").size(12).color(theme::colors().muted),
            action(
                self.build.profile_label(),
                Some(Message::Build(build::Msg::Profile))
            )
            .name("Build profile")
            .width(108),
            icon_action(
                Icon::Play,
                "Run",
                Command::Run.message(self).filter(|_| !self.run.running()),
                self.run.running(),
                true
            ),
            icon_action(
                Icon::Stop,
                "Stop",
                Command::StopRun.message(self),
                false,
                true
            ),
            // After the buttons: its words change, and they must not move.
            text(self.build_label())
                .size(11)
                .color(theme::colors().muted),
            space::horizontal(),
            icon_action(
                Icon::Search,
                "",
                Command::Palette.message(self),
                false,
                false
            )
            .name("Node palette"),
            separator(),
            text("●")
                .color(if self.run.active() {
                    theme::colors().accent
                } else {
                    theme::colors().red
                })
                .size(11),
            text(self.run.engine_label()).size(12),
        ]
        .spacing(6)
        .align_y(iced::alignment::Vertical::Center);
        container(toolbar)
            .padding([0, 10])
            .height(TOOLBAR_HEIGHT - 1)
            .align_y(iced::alignment::Vertical::Center)
            .width(Fill)
            .style(|_| theme::surface(theme::colors().shell))
            .into()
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

    fn central(&self) -> Element<'_, Message> {
        let tabs = self.tab_strip();
        let crumbs = row![
            flat("‹", Command::Go(Go::Back).message(self), false).name("Back"),
            flat("›", Command::Go(Go::Forward).message(self), false).name("Forward"),
            text(self.workspace.document().map_or("", Document::name))
                .size(12)
                .color(theme::colors().muted),
            text("/").size(12).color(theme::colors().muted),
            text(self.workspace.label(self.workspace.active)).size(12),
            space::horizontal(),
            icon_action(
                Icon::Frame,
                "",
                Command::Focus.message(self),
                !self.explorer && !self.inspector,
                false
            )
            .name("Focus on the graph"),
            icon_action(
                Icon::Frame,
                "",
                Command::Camera(CameraAction::FrameAll).message(self),
                false,
                false
            )
            .name("Frame all nodes"),
            icon_action(Icon::Grid, "", Some(Message::Snap), self.snap, false).name("Snap to grid"),
            icon_action(
                Icon::Minus,
                "",
                Command::Camera(CameraAction::ZoomOut).message(self),
                false,
                false
            )
            .name("Zoom out"),
            self.zoom_button(),
            icon_action(
                Icon::Plus,
                "",
                Command::Camera(CameraAction::ZoomIn).message(self),
                false,
                false
            )
            .name("Zoom in"),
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
            symbols: self.authoring().map(visual::authoring::Authoring::symbols),
            declared: self
                .authoring()
                .map_or(0, visual::authoring::Authoring::declared),
            minimap: self.minimap,
            popup_open: self.popup_open(),
            read_only: false,
            flags: self.flags(),
            related: self.related_nodes(),
            carried: self.declarations.carried.is_some(),
            values: self.run_values(),
            lit: self.run_lit(),
        }
        .into();
        let mut central = column![
            container(tabs)
                .padding([0, 6])
                .height(TAB_HEIGHT - 1)
                .align_y(iced::alignment::Vertical::Center)
                .style(|_| theme::surface(theme::colors().tab)),
            line(),
            container(crumbs)
                .padding([0, 6])
                .height(CRUMB_HEIGHT - 1)
                .align_y(iced::alignment::Vertical::Center)
                .style(|_| theme::surface(theme::colors().dock)),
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
                        .style(|_| theme::surface(theme::colors().split)),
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
                    .style(|_| theme::surface(theme::colors().split))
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
        let main = column![reachable(|| self.toolbar()), line(), workspace].height(Fill);
        let overlay: Element<'_, Message> = match self.menu {
            Some(menu) => self.menu_panel(menu),
            None => match self.context {
                Some(request) => self.context_panel(request, TITLE_HEIGHT as f32),
                None if self.given.is_some() => self.given_panel(TITLE_HEIGHT as f32),
                None => self.offer_panel(TITLE_HEIGHT as f32),
            },
        };
        let footer = row![
            text("●").size(10).color(theme::colors().red),
            text("Project:").size(11),
            text(self.project_name()).size(11),
            text(self.build.profile_text()).size(11),
            text("│").size(11).color(theme::colors().muted),
            text("Target: Godot 4.8").size(11),
            text(self.build_label())
                .size(11)
                .color(theme::colors().muted),
            self.document_state(),
            text("Rev").size(11),
            text(self.workspace.revision()).size(11),
            crate::access::status(
                text(self.status)
                    .size(11)
                    .color(theme::colors().muted)
                    .width(Fill)
            ),
            row![
                text(self.selection.len() + usize::from(self.selected_frame.is_some())).size(11),
                text(" selected").size(11)
            ],
            self.zoom_button(),
            flat(
                "Iced 0.14",
                Some(Message::Aid(super::help::Aid::About)),
                false
            ),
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
                .style(|_| theme::surface(theme::colors().title)),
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
        let window = column![
            titlebar,
            line(),
            iced::widget::stack![body, backdrop, overlay].height(Fill),
        ]
        .width(Fill)
        .height(Fill);
        // The second slot is stable so opening a dialog keeps the canvas state.
        let dialog = match reachable(|| self.dialog()) {
            Some(dialog) => Element::from(container(dialog).id(keys::MODAL_ID)),
            None => space::horizontal().height(0).into(),
        };
        iced::widget::stack![window, dialog].into()
    }
}
