//! The workspace: the toolbar over the explorer, the graph and the inspector.

use super::{action, chip, icon_action, line};
use crate::access::reachable;
use crate::graph::{CameraAction, GraphView};
use crate::studio::build;
use crate::studio::files::FileCommand;
use crate::studio::menu::Command;
use crate::studio::navigate::Go;
use crate::studio::resize::Edge;
use crate::studio::workspace::Document;
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, space, text};
use iced::{Element, Fill};

const TOOLBAR_HEIGHT: u32 = 46;
const TAB_HEIGHT: u32 = 35;
const CRUMB_HEIGHT: u32 = 38;
/// The buttons of the toolbar that carry words are all this wide.
const COMMAND_WIDTH: u32 = 96;

fn separator() -> Element<'static, Message> {
    container(space::vertical())
        .width(1)
        .height(24)
        .style(theme::divider)
        .into()
}

impl Studio {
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
            )
            .width(COMMAND_WIDTH),
            text(crate::studio::bindings::shown(Command::File(
                FileCommand::Save
            )))
            .size(11)
            .color(theme::colors().muted),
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
            )
            .width(COMMAND_WIDTH),
            text("Build:").size(12).color(theme::colors().muted),
            action(
                self.build.profile_label(),
                Some(Message::Build(build::Msg::Profile))
            )
            .name("Build profile")
            .width(COMMAND_WIDTH),
            icon_action(
                Icon::Play,
                "Run",
                Command::Run.message(self).filter(|_| !self.run.running()),
                self.run.running(),
                true
            )
            .width(COMMAND_WIDTH),
            icon_action(
                Icon::Stop,
                "Stop",
                Command::StopRun.message(self),
                false,
                true
            )
            .width(COMMAND_WIDTH),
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

    fn central(&self) -> Element<'_, Message> {
        let tabs = self.tab_strip();
        let crumbs = row![
            chip("‹", Command::Go(Go::Back).message(self), false).name("Back"),
            chip("›", Command::Go(Go::Forward).message(self), false).name("Forward"),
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
            pointed: Some(&self.pointed),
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
                .push(self.separator(Edge::Bottom, |_| theme::surface(theme::colors().split)))
                .push(self.bottom());
        }
        central.into()
    }

    /// The toolbar and, under it, the panels around the graph.
    /// The Workspace of a project without visual documents: the ways to get
    /// one, and nothing that belongs to the example kept behind it.
    fn bare_body(&self) -> Element<'_, Message> {
        let command = |command| Command::File(command).message(self);
        let choices = uniform([
            action("Open Document", command(FileCommand::Open)),
            action("New Document", command(FileCommand::New)),
        ]);
        let panel = column![
            text("This project has no visual documents").size(15),
            choices
        ]
        .spacing(12)
        .align_x(iced::Center);
        container(panel).center_x(Fill).center_y(Fill).into()
    }

    /// The toolbar and, under it, the panels around the graph.
    pub(super) fn workspace_body(&self) -> Element<'_, Message> {
        if self.bare() {
            return reachable(|| self.bare_body());
        }
        // Stable child slots keep the canvas identity when side panels hide.
        let left: Element<'_, Message> = if self.explorer {
            row![
                self.project(),
                self.separator(Edge::Left, |_| theme::surface(theme::colors().split))
            ]
            .height(Fill)
            .into()
        } else {
            space::horizontal().width(0).into()
        };
        let right: Element<'_, Message> = if self.inspector {
            row![self.separator(Edge::Right, theme::divider), self.details()]
                .height(Fill)
                .into()
        } else {
            space::horizontal().width(0).into()
        };
        let workspace = row![container(left), self.central(), container(right)].height(Fill);
        column![reachable(|| self.toolbar()), line(), workspace]
            .height(Fill)
            .into()
    }
}
