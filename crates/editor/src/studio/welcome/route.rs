//! What is taken while no graph is in front: in the hub, and in a project that
//! has no visual documents.

use super::{Screen, Shown, Step};
use crate::studio::files::{Action, FileCommand};
use crate::studio::{Command, Message, Studio, assets, build, reference, run};

/// Said when something that needs a document is asked of a project with none.
const BARE: &str = "This project has no visual documents · open or create one";

/// The File commands that need no document in front.
const fn leads(command: FileCommand) -> bool {
    matches!(
        command,
        FileCommand::New
            | FileCommand::NewSample
            | FileCommand::NewProject
            | FileCommand::OpenProject
            | FileCommand::OpenFolder
            | FileCommand::ImportProject
            // A project without visual documents has files all the same.
            | FileCommand::ImportFile
            | FileCommand::CloseProject
            | FileCommand::Open
            | FileCommand::Recent
            | FileCommand::Recover
            | FileCommand::RecoverSaves
            | FileCommand::Preferences
            | FileCommand::ProjectSettings
            | FileCommand::Exit
    )
}

impl Studio {
    /// Whether the panel of a project without documents is what is shown.
    pub(in crate::studio) fn bare(&self) -> bool {
        self.hub.bare && self.hub.screen == Screen::Workspace
    }

    /// Whether no graph is in front, so nothing may act on one unseen.
    pub(in crate::studio) fn confined(&self) -> bool {
        self.hub.bare || self.hub.screen != Screen::Workspace
    }

    /// Whether `message` is left out because it would act on a graph that is
    /// not in front. A project without documents says why.
    pub(in crate::studio) fn held_off(&mut self, message: &Message) -> bool {
        let held = self.confined() && !self.admits(message);
        if held && self.bare() {
            self.status = BARE;
        }
        held
    }

    /// Whether `message` is taken while confined: navigation, preferences,
    /// accessibility, recovery, the environment, exit, and what finishes work.
    fn admits(&self, message: &Message) -> bool {
        match message {
            Message::Access(_)
            // The window is measured on every screen.
            | Message::Resize(_)
            | Message::Authoring(_)
            | Message::ResourceTools(_)
            | Message::ImportFile(_)
            | Message::Contrast
            // What it stands for is asked for again.
            | Message::Shortcut(_)
            | Message::DismissPopup
            | Message::Escape
            | Message::FocusStep(_)
            | Message::DockScroll(..)
            // Asking the engine alone acts on no graph.
            | Message::Reference(
                reference::Msg::Taken(..) | reference::Msg::Prepare | reference::Msg::Cancel,
            )
            | Message::Run(
                run::Msg::Event(..)
                | run::Msg::Printed(..)
                | run::Msg::Passed(..)
                | run::Msg::Kept(_)
                | run::Msg::Stop,
            ) => true,
            // The hub has no menu bar.
            Message::Menu(_) | Message::Submenu(_) | Message::MenuKey(_) => {
                self.hub.screen == Screen::Workspace
            }
            Message::Assets(message) => !matches!(message, assets::Msg::Dropped(_)),
            // A project without documents is still exported.
            Message::Build(build::Msg::Export(build::Event::Ask(_))) => self.bare(),
            Message::Build(message) => matches!(
                message,
                build::Msg::Export(_)
                    | build::Msg::Cancel
                    | build::Msg::Done(..)
                    | build::Msg::Committed(..)
                    | build::Msg::Installed(..)
            ),
            // An open decision keeps every button it has.
            Message::File(action) => {
                self.files.dialog.is_some()
                    || match action {
                        Action::Command(command) => leads(*command),
                        Action::Graph(_) | Action::OfferConnections | Action::AskFormula => false,
                        _ => true,
                    }
            }
            _ => false,
        }
    }

    /// Whether Escape goes back a step of the hub. A dialog is closed first,
    /// and Home with nothing to dismiss, the menu of a tile included, is never
    /// left.
    pub(in crate::studio) fn escape_goes_back(&self) -> bool {
        self.files.dialog.is_none()
            && match self.hub.screen {
                Screen::Welcome(Step::Home) => {
                    !matches!(self.hub.shown, Shown::Nothing) || self.hub.recents.menu().is_some()
                }
                Screen::Welcome(_) => true,
                Screen::Workspace => false,
            }
    }

    /// In the hub the chords of New and Open are about projects.
    pub(in crate::studio) fn hub_chord(&self, command: Command) -> Command {
        if self.hub.screen == Screen::Workspace {
            return command;
        }
        match command {
            Command::File(FileCommand::New) => Command::File(FileCommand::NewProject),
            Command::File(FileCommand::Open) => Command::File(FileCommand::OpenProject),
            other => other,
        }
    }
}

#[cfg(test)]
mod tests;
