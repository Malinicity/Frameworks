//! Document use cases: open, save, close and their interaction state.
//!
//! Filesystem work runs off the interaction path and returns as an `Action`.

mod browse;
mod close;
mod focus;
mod recovery;
mod submit;
#[cfg(test)]
mod tests;

pub use browse::{Browser, Entry, Purpose};
pub use close::After;
pub use focus::Control;
pub use recovery::{Choice, Recovery};

use super::{Message, Studio};
use crate::storage::{self, Base, Disk, Expect, Loaded, StoreError};
use crate::studio::workspace::Binding;
use iced::Task;
use std::path::PathBuf;

pub(super) const NAME_ID: &str = "frameworks-file-name";
/// An id no widget carries: focusing it releases every text field.
const NO_FIELD_ID: &str = "frameworks-no-field";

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
    Exit,
}

#[derive(Clone, Debug)]
pub struct Receipt {
    key: u64,
    tokens: Vec<u64>,
    path: PathBuf,
    after: After,
    result: Result<Base, StoreError>,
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
    Listed(u64, Result<Vec<Entry>, StoreError>),
    Loaded(u64, Result<Loaded, StoreError>),
    Saved(Receipt),
    Draft(recovery::Event),
    /// A background worker ended without producing its result.
    Interrupted,
}

#[derive(Clone, Debug)]
pub enum Dialog {
    Browse(Browser),
    /// Saving needs an explicit decision before it touches this path.
    Confirm {
        key: u64,
        after: After,
        path: PathBuf,
        replace: bool,
        outside: bool,
    },
    Unsaved {
        key: u64,
        after: After,
    },
    Conflict {
        key: u64,
        after: After,
    },
    Recovery(Recovery),
    Notice {
        title: &'static str,
        message: &'static str,
        path: String,
    },
}

pub struct Files {
    pub(super) dialog: Option<Dialog>,
    /// Folder that saves without an extra confirmation.
    root: Option<PathBuf>,
    folder: PathBuf,
    generation: u64,
    /// Documents with a publication in flight.
    saving: Vec<u64>,
    /// Documents whose changes the user chose to drop during a pending exit.
    discarded: Vec<u64>,
    /// The dialog button the keyboard has reached, if any.
    focused: Option<Control>,
    /// An exit is waiting for draft writes to finish.
    exiting: bool,
    drafts: recovery::Drafts,
    /// Background work waits here in tests, so a test decides when and in
    /// which order it runs.
    #[cfg(test)]
    pending: std::collections::VecDeque<Work>,
}

#[cfg(test)]
type Work = Box<dyn FnOnce() -> Action + Send>;

impl Files {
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
            generation: 0,
            saving: Vec::new(),
            discarded: Vec::new(),
            focused: None,
            exiting: false,
            drafts: recovery::Drafts::new(drafts),
            #[cfg(test)]
            pending: std::collections::VecDeque::new(),
        }
    }

    pub(super) fn is_saving(&self, key: u64) -> bool {
        self.saving.contains(&key)
    }
}

impl Studio {
    /// Run filesystem work away from the interface and route its result back.
    pub(super) fn background(
        &mut self,
        work: impl FnOnce() -> Action + Send + 'static,
    ) -> Task<Message> {
        #[cfg(test)]
        {
            self.files.pending.push_back(Box::new(work));
            Task::none()
        }
        #[cfg(not(test))]
        {
            let (send, receive) = iced::futures::channel::oneshot::channel();
            let spawned = std::thread::Builder::new().spawn(move || drop(send.send(work())));
            match spawned {
                Ok(_worker) => Task::perform(receive, |result| match result {
                    Ok(action) => Message::File(action),
                    Err(_cancelled) => Message::File(Action::Interrupted),
                }),
                Err(_unspawned) => Task::done(Message::File(Action::Interrupted)),
            }
        }
    }

    pub(super) fn file_action(&mut self, action: Action) -> Task<Message> {
        let before = self.files.dialog.as_ref().map(std::mem::discriminant);
        let task = self.dispatch(action);
        let opened = self.files.dialog.as_ref().is_some_and(|dialog| {
            !matches!(dialog, Dialog::Browse(_)) && Some(std::mem::discriminant(dialog)) != before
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
            Action::Draft(_) | Action::Listed(..) => None,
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
            Action::Location(_) | Action::Go | Action::Choose(_) | Action::Name(_) => {
                self.browse_action(action)
            }
            Action::Listed(generation, result) => {
                if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
                    browser.listed(generation, result);
                }
                Task::none()
            }
            Action::Submit => self.submit_dialog(),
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
                Some(Dialog::Conflict { key, after }) => self.browse(Purpose::Save { key, after }),
                _ => Task::none(),
            },
            Action::Discard => self.discard_changes(),
            Action::Recovery(choice) => self.recovery_choice(choice),
            Action::Loaded(generation, result) => self.finish_open(generation, result),
            Action::Saved(receipt) => self.finish_save(receipt),
            Action::Draft(event) => self.draft_event(event),
            Action::Interrupted => {
                self.files.saving.clear();
                self.files.drafts.interrupted();
                self.status = StoreError::Io.message();
                Task::none()
            }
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
            FileCommand::Exit => self.request_exit(),
        }
    }

    /// Reset per-graph interface state after a different graph came forward.
    pub(super) fn shown(&mut self, status: &'static str) -> Task<Message> {
        self.select(None);
        self.symbol = None;
        self.add_position = None;
        self.status = status;
        self.camera.sequence = self.camera.sequence.saturating_add(1);
        self.camera.action = crate::graph::CameraAction::FrameAll;
        self.reset_dock_scroll()
    }

    pub(super) fn save(&mut self, key: u64, after: After) -> Task<Message> {
        if self.files.is_saving(key) {
            self.status = "A save of this document is already in progress";
            return Task::none();
        }
        match self
            .workspace
            .get(key)
            .and_then(|document| document.binding().cloned())
        {
            Some(Binding { path, base }) => self.publish(key, after, path, Expect::Matches(base)),
            None => self.browse(Purpose::Save { key, after }),
        }
    }

    pub(super) fn publish(
        &mut self,
        key: u64,
        after: After,
        path: PathBuf,
        expect: Expect,
    ) -> Task<Message> {
        let Some(document) = self.workspace.get(key) else {
            return Task::none();
        };
        if self.files.is_saving(key) {
            self.status = "A save of this document is already in progress";
            return Task::none();
        }
        let data = match document.snapshot() {
            Ok(data) => data,
            Err(error) => {
                self.status = error.message();
                return Task::none();
            }
        };
        let tokens = document.tokens();
        self.files.saving.push(key);
        self.status = "Saving…";
        self.background(move || {
            let result = visual::document::encode(&data)
                .map_err(StoreError::Format)
                .and_then(|text| storage::publish(&Disk, &path, text.as_bytes(), expect));
            Action::Saved(Receipt {
                key,
                tokens,
                path,
                after,
                result,
            })
        })
    }

    fn finish_save(&mut self, receipt: Receipt) -> Task<Message> {
        self.files.saving.retain(|key| *key != receipt.key);
        let Receipt {
            key,
            tokens,
            path,
            after,
            result,
        } = receipt;
        match result {
            Ok(base) => {
                let Some(document) = self.workspace.get_mut(key) else {
                    return Task::none();
                };
                document.written(&tokens, Binding { path, base });
                let dirty = document.is_dirty();
                self.status = if dirty {
                    "Saved · newer edits are not saved yet"
                } else {
                    "Saved"
                };
                Task::batch([self.settle_draft(key), self.after_save(key, after)])
            }
            Err(StoreError::Changed) => {
                self.files.dialog = Some(Dialog::Conflict { key, after });
                self.status = StoreError::Changed.message();
                Task::none()
            }
            Err(error) => {
                self.files.discarded.clear();
                self.status = error.message();
                self.files.dialog = Some(Dialog::Notice {
                    title: "The document was not saved",
                    message: error.message(),
                    path: storage::display(&path),
                });
                Task::none()
            }
        }
    }

    fn confirm_dialog(&mut self) -> Task<Message> {
        match self.files.dialog.take() {
            Some(Dialog::Confirm {
                key,
                after,
                path,
                replace,
                ..
            }) => {
                let expect = if replace { Expect::Any } else { Expect::Absent };
                self.publish(key, after, path, expect)
            }
            Some(Dialog::Conflict { key, after }) => {
                match self
                    .workspace
                    .get(key)
                    .and_then(|document| document.path().map(PathBuf::from))
                {
                    Some(path) => self.publish(key, after, path, Expect::Any),
                    None => Task::none(),
                }
            }
            Some(Dialog::Unsaved { key, after }) => self.save(key, after),
            other => {
                self.files.dialog = other;
                Task::none()
            }
        }
    }

    fn cancel_dialog(&mut self) {
        self.files.dialog = None;
        // Cancelling any step of an exit cancels the exit as a whole.
        self.files.discarded.clear();
        self.files.exiting = false;
    }
}
