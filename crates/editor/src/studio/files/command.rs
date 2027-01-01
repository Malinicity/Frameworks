//! The commands of the File menu, and what each one starts.

use super::{After, Purpose};
use crate::studio::welcome;
use crate::studio::{Message, Studio};
use iced::Task;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileCommand {
    New,
    NewSample,
    NewProject,
    OpenProject,
    OpenFolder,
    ImportProject,
    /// A media file of the disk, into the open project.
    ImportFile,
    CloseProject,
    /// Open one document.
    Open,
    Save,
    SaveAs,
    SaveAll,
    /// Make the document in front the one its project opens.
    StartupDocument,
    Close,
    Recover,
    /// Finish the saves of several documents that an earlier run left unfinished.
    RecoverSaves,
    Recent,
    Revert,
    Merge,
    /// Show what is different from the saved file, or from another one.
    Compare,
    CompareWith,
    Preferences,
    /// The name and the main scene of the open project.
    ProjectSettings,
    Exit,
    SaveTemplate,
    /// The dialogues of the document, written as Rust for the game's library.
    WriteContent,
    InsertTemplate,
    /// A copy of the document in front at another path.
    ExportDocument,
    /// The last generated crate, copied to a folder.
    ExportSource,
    /// A draft of a report, written where its author chooses.
    ReportIssue,
}

impl Studio {
    pub(super) fn file_command(&mut self, command: FileCommand) -> Task<Message> {
        if self.files.dialog.is_some() && command != FileCommand::Exit {
            return Task::none();
        }
        // The example, or what stood for the last closed document, makes way
        // for a blank document asked of the hub.
        let spare = (command == FileCommand::New && self.confined())
            .then(|| self.workspace.placeholder())
            .flatten();
        if matches!(
            command,
            FileCommand::New
                | FileCommand::NewSample
                | FileCommand::NewProject
                | FileCommand::OpenProject
                | FileCommand::OpenFolder
                | FileCommand::ImportProject
                | FileCommand::CloseProject
                | FileCommand::Open
                | FileCommand::Recent
        ) {
            if self.hub.recovering_root().is_some() {
                self.status = crate::studio::welcome::RECOVERING;
                return Task::none();
            }
            if self.hub.publishing() {
                self.status = crate::studio::welcome::PUBLISHING;
                return Task::none();
            }
            self.hub.navigated();
        }
        let active = self.workspace.active.document();
        match command {
            FileCommand::New | FileCommand::NewSample => {
                let created = if command == FileCommand::New {
                    self.workspace.create()
                } else {
                    self.workspace.create_sample()
                };
                match created {
                    Ok(()) => {
                        self.hub.show_workspace();
                        let retired = spare.map(|key| self.remove_document(key));
                        let shown = self.shown("New document");
                        Task::batch(retired.into_iter().chain([shown]))
                    }
                    Err(error) => {
                        self.status = error.message();
                        Task::none()
                    }
                }
            }
            FileCommand::NewProject => self.hub_message(welcome::Msg::New),
            FileCommand::OpenProject => self.browse(Purpose::Manifest),
            FileCommand::OpenFolder => self.browse(Purpose::Folder),
            FileCommand::ImportProject => self.browse(Purpose::Import),
            FileCommand::ImportFile => self.choose_import(),
            FileCommand::CloseProject => self.close_project(),
            FileCommand::Open => self.browse(Purpose::Open),
            FileCommand::Save => self.save(active, After::Stay),
            FileCommand::SaveAs => self.browse(Purpose::Save {
                key: active,
                after: After::Stay,
            }),
            FileCommand::SaveAll => self.save_all(),
            FileCommand::StartupDocument => self.set_startup(),
            FileCommand::Close => self.close_document(active),
            FileCommand::Recover => self.scan_drafts(true),
            FileCommand::RecoverSaves => {
                self.hub.give_up_start();
                self.recover_sets()
            }
            FileCommand::Recent => self.show_recent(),
            FileCommand::Revert => self.request_revert(),
            FileCommand::Merge => self.request_merge(),
            FileCommand::Compare => self.compare_saved(),
            FileCommand::CompareWith => self.compare_with(),
            FileCommand::Preferences => self.open_settings(),
            FileCommand::ProjectSettings => self.open_project_settings(),
            FileCommand::Exit => self.request_exit(),
            FileCommand::SaveTemplate => self.browse(Purpose::SaveTemplate),
            FileCommand::WriteContent => {
                let key = self.workspace.active.document();
                self.browse(Purpose::Content { key })
            }
            FileCommand::InsertTemplate => self.browse(Purpose::InsertTemplate),
            FileCommand::ExportDocument => self.browse(Purpose::Copy { key: active }),
            FileCommand::ExportSource => {
                let stale = self.build.generated_stale(&self.workspace);
                self.browse(Purpose::Source { stale })
            }
            FileCommand::ReportIssue => self.browse(Purpose::Report),
        }
    }
}
