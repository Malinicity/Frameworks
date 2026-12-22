//! The ways to start something from Home, and what the machine needs for it.

use super::new::alert;
use super::steps::place;
use super::{command, heading, hub, muted, press, primary};
use crate::storage;
use crate::studio::files::FileCommand;
use crate::studio::view::{environment, reopen};
use crate::studio::welcome::{Msg, Request};
use crate::studio::{Message, Studio, reference};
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
        let import = Some(command(FileCommand::ImportProject));
        let mut others = row![press("Import Godot Project", import)].spacing(8);
        // What is behind the hub, when there is something to go back to.
        if self.hub.over_workspace()
            || self.project_path().is_some()
            || self.workspace.placeholder().is_none()
        {
            others = others.push(press("Resume Workspace", Some(hub(Msg::Resume))));
        }
        let mut body = column![heading("Start"), main.wrap(), others.wrap()].spacing(12);
        if let Some(again) = self.hub.reinspect() {
            body = body.push(self.awaited_catalog(again));
        }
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

    /// The catalog a review went without, and the way back to that review.
    fn awaited_catalog(&self, again: &Request) -> Element<'_, Message> {
        let busy = self.reference.busy();
        let mut shown = column![heading("Godot 4.8 catalog")].spacing(6);
        shown = shown.push(place(again.path()));
        if busy {
            shown = shown.push(muted("Preparing the catalog…"));
            let cancel = Message::Reference(reference::Msg::Cancel);
            shown = shown.push(press("Cancel Preparing", Some(cancel)));
        } else {
            if let Some(why) = &self.reference.failed {
                shown = shown.push(alert(why.as_str()));
            }
            let prepare = Message::Reference(reference::Msg::Prepare);
            let inspect = hub(Msg::Ask(again.clone()));
            let buttons = row![
                primary("Inspect Project Again", Some(inspect)),
                press("Prepare Godot 4.8 catalog", Some(prepare)),
            ]
            .spacing(8);
            shown = shown.push(buttons.wrap());
        }
        container(shown)
            .padding(12)
            .width(Fill)
            .style(theme::panel)
            .into()
    }
}
