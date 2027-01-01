//! The decisions that wait for the user, one at a time.

use super::{After, Browser, NameForm, Offers, Question, RecentList, Recovery, Review};
use crate::storage::{Base, Expect};
use crate::studio::workspace::GraphTab;
use std::path::PathBuf;

#[derive(Debug)]
pub enum Dialog {
    Browse(Browser),
    /// What differs between the document and a file, side by side.
    Diff(Box<super::diff::Diff>),
    /// What is typed to find a command among those of the menus.
    Commands(String),
    /// The keys of the commands, which are changed there.
    Shortcuts(Box<crate::studio::bindings::Form>),
    /// A formula to turn into nodes, and why the last one was refused.
    Formula {
        text: String,
        error: Option<&'static str>,
    },
    /// Saving needs an explicit decision before it touches this path. The
    /// decision covers the content in `expect` and nothing newer.
    Confirm {
        key: u64,
        after: After,
        path: PathBuf,
        expect: Expect,
        outside: bool,
    },
    /// What the project file names now and would name, before it is replaced.
    Startup(Box<crate::studio::welcome::entry::Order>),
    Unsaved {
        key: u64,
        after: After,
    },
    Conflict {
        key: u64,
        after: After,
        path: PathBuf,
        observed: Expect,
    },
    /// Replacing this schema 1 file needs consent; a copy of it is kept first.
    Upgrade {
        key: u64,
        after: After,
        path: PathBuf,
        expect: Expect,
    },
    /// The last publication of this document could not be read back.
    Unverified {
        key: u64,
    },
    Recovery(Recovery),
    /// A record of an interrupted save that this editor cannot show it wrote.
    /// Nothing happens until the user allows it, and `files` are what it would
    /// replace.
    Unproven {
        journal: PathBuf,
        files: Vec<PathBuf>,
        seal: Base,
    },
    GraphName(NameForm),
    Settings(Box<crate::studio::settings::Form>),
    /// The name and the main scene of the open project.
    Project(Box<crate::studio::project_settings::Form>),
    Recent(RecentList),
    Revert(Question),
    Merge(Review),
    Connect(Offers),
    /// What to export the game with, and where to.
    Export(Box<crate::studio::build::Form>),
    /// A scene, a node or a resource of the project is being chosen.
    Assets(Box<crate::studio::assets::Form>),
    /// What the rows of a spreadsheet would change in a table, or why they
    /// cannot be taken.
    Rows(Box<crate::studio::contents::Sheet>),
    /// Scenes of the project use something a new library changes.
    Migrate(std::sync::Arc<builder::Migration>),
    /// What a new name changes in other documents of the project.
    Spread(Box<crate::studio::navigate::Spread>),
    /// A tool of the project is chosen, shown and applied.
    ResourceTools(Box<crate::studio::resource_tools::Form>),
    /// How one file of the project is imported.
    ImportOptions(Box<crate::studio::import_options::Form>),
    /// Where in the project a file of the disk is brought.
    ImportFile(Box<crate::studio::import_file::Form>),
    DeleteGraph {
        tab: GraphTab,
    },
    /// An adopted project whose migration report was not written. It is left
    /// only by retrying it or giving it up.
    Report(Box<crate::studio::welcome::Pending>),
    /// The profile a build uses, and what it builds for.
    BuildSettings,
    /// What Frameworks is and which build this is.
    About,
    /// Copies that would replace what is there.
    Replace(Box<super::Delivery>),
    Notice {
        title: &'static str,
        message: &'static str,
        path: String,
    },
    /// A change of declarations that removes nodes, connections or graphs.
    /// Nothing happens until it is confirmed.
    Impact {
        key: u64,
        plan: Box<visual::authoring::Plan>,
    },
}

impl crate::studio::Studio {
    /// Close the list of commands and do the one that was picked.
    pub(super) fn pick_command(
        &mut self,
        command: crate::studio::Command,
    ) -> iced::Task<crate::studio::Message> {
        if !matches!(self.files.dialog, Some(Dialog::Commands(_))) {
            return iced::Task::none();
        }
        self.files.dialog = None;
        match command.message(self) {
            Some(message) => self.update(message),
            None => iced::Task::none(),
        }
    }
}
