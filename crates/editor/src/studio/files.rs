//! Document use cases: open, save, close and their interaction state.
//!
//! Filesystem work runs off the interaction path and returns as an `Action`.
//! Every unit of work names the result it yields if its worker is lost, so a
//! failure settles that operation and no other.

mod browse;
mod close;
mod connect;
mod focus;
mod graphs;
mod merge;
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
pub use focus::Control;
pub use graphs::{FIELD_ID as GRAPH_FIELD_ID, GraphCommand, NameForm, NameTarget};
pub use merge::Review;
pub use recent::{RecentChoice, RecentList};
pub use recovery::{Choice, Recovery};
pub use revert::Question;
pub use save::Receipt;
pub use set::SetReceipt;

use super::{Message, Studio};
use crate::storage::{self, Expect, Loaded, StoreError};
use crate::studio::workspace::GraphTab;
use iced::Task;
use std::path::PathBuf;

pub(super) const NAME_ID: &str = "frameworks-file-name";
/// An id no widget carries: focusing it releases every text field.
pub(super) const NO_FIELD_ID: &str = "frameworks-no-field";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileCommand {
    New,
    NewSample,
    Open,
    Save,
    SaveAs,
    SaveAll,
    Close,
    Recover,
    Recent,
    Revert,
    Merge,
    Exit,
}

#[derive(Clone, Debug)]
pub enum Action {
    Command(FileCommand),
    Cancel,
    Location(String),
    Go,
    Choose(Entry),
    Name(String),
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
    Saved(Receipt),
    SavedSet(SetReceipt),
    /// What became of sets that an earlier run left unfinished.
    Journals(Vec<crate::storage::journal::Recovered>),
    Verified(verify::Check),
    Draft(recovery::Event),
    Graph(GraphCommand),
    Recent(recent::Event),
    RecentChoice(RecentChoice),
    Reverted(revert::Request),
    MergeRead(merge::Request),
    MergeCheck(merge::Recheck),
    MergeSide(usize),
    MergeShow(usize),
    OfferConnections,
    Connect(usize),
}

#[derive(Clone, Debug)]
pub enum Dialog {
    Browse(Browser),
    /// Saving needs an explicit decision before it touches this path. The
    /// decision covers the content in `expect` and nothing newer.
    Confirm {
        key: u64,
        after: After,
        path: PathBuf,
        expect: Expect,
        outside: bool,
    },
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
    GraphName(NameForm),
    Recent(RecentList),
    Revert(Question),
    Merge(Review),
    Connect(Offers),
    DeleteGraph {
        tab: GraphTab,
    },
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
            !matches!(dialog, Dialog::Browse(_) | Dialog::GraphName(_))
                && Some(std::mem::discriminant(dialog)) != before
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
            Action::Draft(_) | Action::Listed(..) | Action::Recent(recent::Event::Stored(_)) => {
                None
            }
            _ => self.files.focused.take(),
        };
        if let (Action::Default, Some(control)) = (&action, focused) {
            return self.file_action(control.action());
        }
        match action {
            Action::Command(command) => self.file_command(command),
            Action::Cancel => {
                self.cancel_dialog();
                Task::none()
            }
            Action::Location(_) | Action::Go | Action::Choose(_) => self.browse_action(action),
            Action::Name(_) => self.type_name(action),
            Action::Graph(command) => self.graph_command(command),
            Action::Listed(generation, result) => {
                if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
                    browser.listed(generation, result);
                }
                Task::none()
            }
            Action::Submit => match self.files.dialog {
                Some(Dialog::GraphName(_)) => self.submit_graph_name(),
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
            Action::Discard => self.discard_changes(),
            Action::Recovery(choice) => self.recovery_choice(choice),
            Action::Loaded(generation, result) => self.finish_open(generation, result),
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
            FileCommand::Exit => self.request_exit(),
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

    fn confirm_dialog(&mut self) -> Task<Message> {
        match self.files.dialog.take() {
            Some(Dialog::Confirm {
                key,
                after,
                path,
                expect,
                ..
            }) => self.publish(key, after, path, expect),
            Some(Dialog::Conflict {
                key,
                after,
                path,
                observed,
            }) => self.publish(key, after, path, observed),
            Some(Dialog::Unsaved { key, after }) => self.save(key, after),
            Some(Dialog::Unverified { key }) => self.verify_publication(key),
            Some(Dialog::Upgrade {
                key,
                after,
                path,
                expect,
            }) => self.publish_with(key, after, path, expect, true),
            Some(Dialog::DeleteGraph { tab }) => self.delete_graph(tab),
            Some(Dialog::Revert(question)) => self.confirm_revert(&question),
            Some(Dialog::Merge(review)) => self.confirm_merge(review),
            Some(Dialog::Impact { key, plan }) => {
                self.confirm_impact(key, *plan);
                Task::none()
            }
            other => {
                self.files.dialog = other;
                Task::none()
            }
        }
    }

    fn cancel_dialog(&mut self) {
        if let Some(Dialog::Merge(_)) = self.files.dialog.take() {
            self.status = "Merge cancelled";
        }
        // Cancelling any step of an exit cancels the exit as a whole.
        self.files.discarded.clear();
        self.files.exiting = false;
    }
}
