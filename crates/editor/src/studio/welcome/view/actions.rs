//! The ways to start something from Home, and what the machine needs for it.

use super::{command, heading, hub, muted, press, primary};
use crate::storage;
use crate::studio::files::FileCommand;
use crate::studio::view::{environment, reopen};
use crate::studio::welcome::{Msg, Request};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, text};
use iced::{Element, Fill};

impl Studio {
    pub(super) fn start_actions(&self) -> Element<'_, Message> {
        let main = row![
            primary("New Project", Some(hub(Msg::New))),
            primary("Open Project", Some(command(FileCommand::OpenProject))),
        ]
        .spacing(8);
        let others = row![
            press(
                "Import Godot Project",
                Some(command(FileCommand::ImportProject))
            ),
            press("Open Document", Some(command(FileCommand::Open))),
            press("Open Folder", Some(command(FileCommand::OpenFolder))),
            // What is behind the hub, when there is something to go back to.
            if self.hub.over_workspace()
                || self.project_path().is_some()
                || self.workspace.placeholder().is_none()
            {
                press("Resume Workspace", Some(hub(Msg::Resume)))
            } else {
                press("Blank Document", Some(command(FileCommand::New)))
            },
        ]
        .spacing(8);
        let mut body = column![heading("Start"), main.wrap(), others.wrap()].spacing(12);
        let offered = self.startup_project();
        if let Some(root) = offered.filter(|_| !self.prefs.reopen_last_project) {
            let open = hub(Msg::Ask(Request::OpenFolder(root.to_path_buf())));
            let shown = column![
                heading("Startup project"),
                muted(storage::display(root)).wrapping(text::Wrapping::Glyph),
                press("Open Startup Project", Some(open)),
            ]
            .spacing(6);
            body = body.push(container(shown).padding(12).width(Fill).style(theme::panel));
        }
        body.push(reopen(self, "Reopen last project on startup"))
            .push(
                container(environment(&self.authoring))
                    .padding(12)
                    .width(Fill)
                    .style(theme::panel),
            )
            .into()
    }
}
