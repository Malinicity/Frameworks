//! The column of the ways to start something, what the machine needs for it and
//! the catalog a review waits for.

use super::new::alert;
use super::steps::place;
use super::{command, hub, muted, press, primary};
use crate::access::button;
use crate::storage;
use crate::studio::files::FileCommand;
use crate::studio::view::{environment, frame};
use crate::studio::welcome::{Msg, Request, Step};
use crate::studio::{Message, Studio, reference};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, scrollable, text};
use iced::{Element, Fill};

const WIDTH: u32 = 250;

fn entry<'a>(label: &'a str, message: Message, on: bool) -> Element<'a, Message> {
    button(text(label).size(13).width(Fill).center())
        .width(Fill)
        .padding([7, 10])
        .style(if on { theme::selected } else { theme::raised })
        .on_press(message)
        .into()
}

impl Studio {
    /// `at` is the page of the window that is in front.
    pub(super) fn sidebar(&self, at: Step) -> Element<'_, Message> {
        let import = command(FileCommand::ImportProject);
        let mut body = column![
            entry("Recent Projects", hub(Msg::Home), at == Step::Home),
            entry("New Project", hub(Msg::New), at == Step::New),
            entry("Import Godot Project", import, false),
        ]
        .spacing(4);
        // What is behind the hub, when there is something to go back to.
        if self.hub.over_workspace()
            || self.project_path().is_some()
            || self.workspace.placeholder().is_none()
        {
            body = body.push(entry("Resume Workspace", hub(Msg::Resume), false));
        }
        let offered = self.startup_project();
        if let Some(root) = offered.filter(|_| !self.prefs.reopen_last_project) {
            let open = hub(Msg::Ask(Request::OpenFolder(root.to_path_buf())));
            let shown = column![
                frame::category("Startup project"),
                muted(storage::display(root)).wrapping(text::Wrapping::Glyph),
                uniform([press("Open Startup Project", Some(open)).padding([7, 10])]).fill(),
            ]
            .spacing(6);
            body = body.push(shown);
        }
        // Not boxed: its button is as wide as the entries above it.
        body = body.push(environment(&self.authoring));
        container(scrollable(body.padding(10)).height(Fill))
            .width(WIDTH)
            .height(Fill)
            .style(|_| theme::surface(theme::colors().shell))
            .into()
    }

    /// The catalog a review went without, and the way back to that review.
    pub(super) fn awaited_catalog(&self, again: &Request) -> Element<'_, Message> {
        let busy = self.reference.busy();
        let mut shown = column![text("Godot 4.8 catalog").size(14)].spacing(6);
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
            let buttons = uniform([
                primary("Inspect Project Again", Some(inspect)),
                press("Prepare Godot 4.8 catalog", Some(prepare)),
            ])
            .spacing(8.0);
            shown = shown.push(buttons);
        }
        container(shown)
            .padding(12)
            .width(Fill)
            .style(theme::panel)
            .into()
    }
}
