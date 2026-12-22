//! Document use cases: open, save, close and their interaction state.
//!
//! Filesystem work runs off the interaction path and returns as an `Action`.
//! Every unit of work names the result it yields if its worker is lost, so a
//! failure settles that operation and no other.

mod browse;
mod close;
mod compare;
mod connect;
mod content;
mod decide;
mod dialog;
mod diff;
mod focus;
mod graphs;
mod merge;
mod projects;
mod recent;
mod recovery;
mod report;
mod revert;
mod save;
mod set;
mod submit;
#[cfg(test)]
mod tests;
mod verify;

pub use browse::{Browser, Entry, Listing, Purpose};
pub use close::After;
pub use connect::Offers;
pub use dialog::Dialog;
pub use diff::{Diff, Msg as DiffMsg};
pub use focus::Control;
pub use graphs::{FIELD_ID as GRAPH_FIELD_ID, GraphCommand, NameForm, NameTarget};
pub use merge::Review;
use projects::Ready;
pub use recent::{RecentChoice, RecentList};
pub use recovery::{Choice, Recovery};
pub use revert::Question;
pub use save::Receipt;
pub use set::SetReceipt;

use super::{Message, Studio};
use crate::storage::{self, Loaded, StoreError};
use iced::Task;
use std::path::PathBuf;

pub(super) const NAME_ID: &str = "frameworks-file-name";
pub(super) const COMMANDS_ID: &str = "frameworks-command-search";
pub(super) const FORMULA_ID: &str = "frameworks-formula";
/// An id no widget carries: focusing it releases every text field.
pub(super) const NO_FIELD_ID: &str = "frameworks-no-field";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileCommand {
    New,
    NewSample,
    NewProject,
    CloseProject,
    Open,
    Save,
    SaveAs,
    SaveAll,
    Close,
    Recover,
    Recent,
    Revert,
    Merge,
    /// Show what is different from the saved file, or from another one.
    Compare,
    CompareWith,
    Preferences,
    Exit,
    SaveTemplate,
    /// The dialogues of the document, written as Rust for the game's library.
    WriteContent,
    InsertTemplate,
}

#[derive(Clone, Debug)]
pub enum Action {
    Command(FileCommand),
    Cancel,
    Location(String),
    Go,
    Choose(Entry),
    Name(String),
    /// The text of a field of the preferences was edited.
    Setting(super::settings::Field, String),
    /// Return a field of the preferences to its default.
    ClearSetting(super::settings::Field),
    Submit,
    Confirm,
    /// Enter outside a text field. Only non-destructive defaults react to it.
    Default,
    /// Keep the conflicting file and choose another destination.
    SaveCopy,
    Discard,
    Recovery(Choice),
    Listed(u64, Result<Listing, StoreError>),
    Loaded(u64, Result<Loaded, StoreError>),
    /// The text of a spreadsheet chosen for a table.
    Rows(u64, Result<String, &'static str>),
    /// The project that was asked for is ready, or could not be started.
    Begun(u64, Result<Ready, StoreError>),
    Saved(Receipt),
    SavedSet(SetReceipt),
    /// Why nothing may write in the project chosen, once its earlier changes were looked at.
    Settled(Option<String>),
    /// What became of sets that an earlier run left unfinished.
    Journals(Vec<crate::storage::journal::Recovered>),
    Verified(verify::Check),
    Draft(recovery::Event),
    Graph(GraphCommand),
    Recent(recent::Event),
    RecentChoice(RecentChoice),
    Reverted(revert::Request),
    /// The file that was asked to compare with.
    Compared(u64, Result<Loaded, StoreError>),
    Diff(diff::Msg),
    AskFormula,
    /// The formula in its dialog, as it is typed.
    Formula(String),
    /// What is typed to find a command.
    Commands(String),
    Pick(crate::studio::Command),
    MergeRead(merge::Request),
    MergeCheck(merge::Recheck),
    MergeSide(usize),
    MergeShow(usize),
    OfferConnections,
    Connect(usize),
    /// What the engine named in the preferences answered.
    Checked(u64, Result<Option<std::path::PathBuf>, String>),
}

pub struct Files {
    pub(super) dialog: Option<Dialog>,
    /// Folder that saves without an extra confirmation.
    root: Option<PathBuf>,
    folder: PathBuf,
    /// Identity of the last background operation or chooser issued.
    operations: u64,
    saving: Vec<save::Flight>,
    /// Where the intent of a multi-document save is recorded.
    journals: Option<PathBuf>,
    /// Documents whose changes the user chose to drop during a pending exit.
    discarded: Vec<u64>,
    /// The dialog button the keyboard has reached, if any.
    focused: Option<Control>,
    /// An exit is waiting for draft work to finish.
    exiting: bool,
    drafts: recovery::Drafts,
    notices: set::Notices,
    recents: recent::Recents,
    /// The revert read whose result is still wanted.
    reverting: Option<u64>,
    merging: Option<u64>,
    /// The comparison whose file is still wanted, and its document.
    comparing: Option<(u64, u64)>,
    /// Background work waits here in tests, so a test decides when and in
    /// which order it runs, or that its worker is lost.
    #[cfg(test)]
    pending: std::collections::VecDeque<Work>,
}

#[cfg(test)]
struct Work {
    lost: Action,
    run: Box<dyn FnOnce() -> Action + Send>,
}

impl Files {
    /// Put a decision in front of the user, with no button chosen yet.
    pub(super) fn ask(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.focused = None;
    }

    pub(super) fn new(folder: Option<PathBuf>, drafts: Option<PathBuf>) -> Self {
        // Without a resolvable root every destination asks for confirmation.
        let root = folder.and_then(|folder| storage::resolve(&folder).ok());
        Self {
            folder: match &root {
                Some(root) => root.clone(),
                None => PathBuf::from("."),
            },
            root,
            dialog: None,
            operations: 0,
            saving: Vec::new(),
            journals: drafts
                .as_deref()
                .map(|folder| folder.with_file_name("journals")),
            discarded: Vec::new(),
            focused: None,
            exiting: false,
            notices: set::Notices::default(),
            recents: recent::Recents::new(drafts.as_deref()),
            reverting: None,
            merging: None,
            comparing: None,
            drafts: recovery::Drafts::new(drafts),
            #[cfg(test)]
            pending: std::collections::VecDeque::new(),
        }
    }

    pub(super) fn is_saving(&self, key: u64) -> bool {
        self.saving.iter().any(|flight| flight.key() == key)
    }

    /// An identity no earlier operation had. `None` once they are exhausted.
    fn next_operation(&mut self) -> Option<u64> {
        self.operations = self.operations.checked_add(1)?;
        Some(self.operations)
    }
}

impl Studio {
    /// Run filesystem work away from the interface and route its result back.
    /// `lost` is delivered instead if no worker can report.
    pub(super) fn background(
        &mut self,
        lost: Action,
        work: impl FnOnce() -> Action + Send + 'static,
    ) -> Task<Message> {
        #[cfg(test)]
        {
            self.files.pending.push_back(Work {
                lost,
                run: Box::new(work),
            });
            Task::none()
        }
        #[cfg(not(test))]
        {
            let (send, receive) = iced::futures::channel::oneshot::channel();
            let spawned = std::thread::Builder::new().spawn(move || drop(send.send(work())));
            match spawned {
                Ok(_worker) => Task::perform(receive, move |result| match result {
                    Ok(action) => Message::File(action),
                    Err(_cancelled) => Message::File(lost.clone()),
                }),
                Err(_unspawned) => Task::done(Message::File(lost)),
            }
        }
    }

    pub(super) fn file_action(&mut self, action: Action) -> Task<Message> {
        let before = self.files.dialog.as_ref().map(std::mem::discriminant);
        let task = self.dispatch(action);
        self.files.next_notice();
        let opened = self.files.dialog.as_ref().is_some_and(|dialog| {
            !matches!(
                dialog,
                Dialog::Browse(_)
                    | Dialog::GraphName(_)
                    | Dialog::Settings(_)
                    | Dialog::Formula { .. }
            ) && Some(std::mem::discriminant(dialog)) != before
        });
        if opened {
            // A field behind the decision would otherwise capture Enter.
            return Task::batch([task, iced::widget::operation::focus(NO_FIELD_ID)]);
        }
        task
    }

    fn dispatch(&mut self, action: Action) -> Task<Message> {
        // Focus belongs to the dialog as it was shown; any decision ends it.
        let focused = match action {
            Action::Draft(_)
            | Action::Listed(..)
            | Action::Checked(..)
            | Action::Recent(recent::Event::Stored(_)) => None,
            _ => self.files.focused.take(),
        };
        if let (Action::Default, Some(control)) = (&action, focused) {
            return self.file_action(control.action());
        }
        match action {
            Action::Command(command) => self.file_command(command),
            Action::Checked(token, engine) => self.settings_checked(token, engine),
            Action::Settled(why) => {
                self.project_settled(why);
                Task::none()
            }
            Action::Cancel => {
                self.cancel_dialog();
                Task::none()
            }
            Action::Location(_) | Action::Go | Action::Choose(_) => self.browse_action(action),
            Action::Name(_) => self.type_name(action),
            Action::Setting(field, value) => {
                self.type_setting(field, value);
                Task::none()
            }
            Action::ClearSetting(field) => {
                self.type_setting(field, String::new());
                Task::none()
            }
            Action::Graph(command) => self.graph_command(command),
            Action::Listed(generation, result) => {
                if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
                    browser.listed(generation, result);
                }
                Task::none()
            }
            Action::Submit => match self.files.dialog {
                Some(Dialog::GraphName(_)) => self.submit_graph_name(),
                Some(Dialog::Settings(_)) => self.submit_settings(),
                Some(Dialog::Formula { .. }) => self.express_formula(),
                Some(Dialog::Commands(ref query)) => {
                    let first = self.commands(query).first().map(|held| held.command);
                    first.map_or_else(Task::none, |command| self.pick_command(command))
                }
                _ => self.submit_dialog(),
            },
            Action::Confirm => self.confirm_dialog(),
            Action::Default => match self.files.dialog {
                Some(Dialog::Unsaved { .. }) => self.confirm_dialog(),
                Some(Dialog::Notice { .. }) => {
                    self.cancel_dialog();
                    Task::none()
                }
                _ => Task::none(),
            },
            Action::SaveCopy => match self.files.dialog {
                Some(Dialog::Conflict { key, after, .. }) => {
                    self.browse(Purpose::Save { key, after })
                }
                Some(Dialog::Unverified { key }) => self.browse(Purpose::Save {
                    key,
                    after: After::Stay,
                }),
                _ => Task::none(),
            },
            Action::Discard => match self.files.dialog {
                Some(Dialog::Unproven { .. }) => self.set_journal_aside(),
                Some(Dialog::Trust(_)) => self.decline_trust(),
                _ => self.discard_changes(),
            },
            Action::Recovery(choice) => self.recovery_choice(choice),
            Action::Loaded(generation, result) => self.finish_open(generation, result),
            Action::Rows(generation, read) => {
                self.finish_rows(generation, read);
                Task::none()
            }
            Action::Begun(generation, result) => self.project_begun(generation, result),
            Action::Saved(receipt) => self.finish_save(receipt),
            Action::SavedSet(receipt) => self.finish_set(receipt),
            Action::Journals(outcomes) => {
                self.report_sets(outcomes);
                Task::none()
            }
            Action::Verified(check) => self.finish_verification(check),
            Action::Draft(event) => self.draft_event(event),
            Action::Recent(event) => self.recent_event(event),
            Action::RecentChoice(choice) => self.recent_choice(choice),
            Action::Reverted(request) => self.finish_revert(request),
            Action::Compared(operation, read) => self.finish_comparison(operation, read),
            Action::Diff(message) => self.diff(message),
            Action::Commands(query) => {
                if let Some(Dialog::Commands(held)) = &mut self.files.dialog {
                    *held = query;
                }
                Task::none()
            }
            Action::Pick(command) => self.pick_command(command),
            Action::AskFormula => self.ask_formula(),
            Action::Formula(typed) => {
                if let Some(Dialog::Formula { text, error }) = &mut self.files.dialog {
                    (*text, *error) = (typed, None);
                }
                Task::none()
            }
            Action::MergeRead(request) => self.finish_merge_read(request),
            Action::MergeCheck(recheck) => self.finish_merge_check(recheck),
            Action::MergeSide(index) => self.choose_merge_side(index),
            Action::MergeShow(index) => self.show_merge_subject(index),
            Action::OfferConnections => self.offer_connections(),
            Action::Connect(index) => self.connect_offer(index),
        }
    }

    fn file_command(&mut self, command: FileCommand) -> Task<Message> {
        if self.files.dialog.is_some() && command != FileCommand::Exit {
            return Task::none();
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
                    Ok(()) => self.shown("New document"),
                    Err(error) => {
                        self.status = error.message();
                        Task::none()
                    }
                }
            }
            FileCommand::NewProject => self.browse(Purpose::Project),
            FileCommand::CloseProject => self.close_project(),
            FileCommand::Open => self.browse(Purpose::Open),
            FileCommand::Save => self.save(active, After::Stay),
            FileCommand::SaveAs => self.browse(Purpose::Save {
                key: active,
                after: After::Stay,
            }),
            FileCommand::SaveAll => self.save_all(),
            FileCommand::Close => self.close_document(active),
            FileCommand::Recover => self.scan_drafts(true),
            FileCommand::Recent => self.show_recent(),
            FileCommand::Revert => self.request_revert(),
            FileCommand::Merge => self.request_merge(),
            FileCommand::Compare => self.compare_saved(),
            FileCommand::CompareWith => self.compare_with(),
            FileCommand::Preferences => self.open_settings(),
            FileCommand::Exit => self.request_exit(),
            FileCommand::SaveTemplate => self.browse(Purpose::SaveTemplate),
            FileCommand::WriteContent => {
                let key = self.workspace.active.document();
                self.browse(Purpose::Content { key })
            }
            FileCommand::InsertTemplate => self.browse(Purpose::InsertTemplate),
        }
    }

    /// Reset per-graph interface state after a different graph came forward.
    pub(super) fn shown(&mut self, status: &'static str) -> Task<Message> {
        self.select(None);
        self.declarations.select(None);
        self.add_position = None;
        self.status = status;
        self.camera.sequence = self.camera.sequence.saturating_add(1);
        self.camera.action = crate::graph::CameraAction::FrameAll;
        self.reset_dock_scroll()
    }
}
