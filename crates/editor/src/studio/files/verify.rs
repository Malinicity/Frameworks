//! Publications that committed but could not be read back.
//!
//! Such a write settles nothing: the document stays dirty, keeps its history
//! and its recovery draft, and no pending close or exit continues. Only seeing
//! the published bytes in the file again turns it into a save.

use super::{Action, After, Dialog};
use crate::storage::{self, Disk, Expect, StoreError};
use crate::studio::workspace::{Binding, Version};
use crate::studio::{Message, Studio};
use iced::Task;

#[derive(Clone, Debug)]
pub struct Check {
    key: u64,
    ticket: u64,
    binding: Binding,
    result: Result<Expect, StoreError>,
}

impl Studio {
    pub(super) fn hold_unverified(
        &mut self,
        key: u64,
        version: Version,
        binding: Binding,
    ) -> Task<Message> {
        let Some(document) = self.workspace.get_mut(key) else {
            return Task::none();
        };
        document.hold_unverified(version, binding);
        // An exit waiting on this save is over; it must be asked for again.
        self.files.discarded.clear();
        self.files.exiting = false;
        self.files.dialog = Some(Dialog::Unverified { key });
        self.status = "Not confirmed · the file could not be read back as written";
        Task::none()
    }

    /// Read the destination again and compare it with what was published.
    pub(super) fn verify_publication(&mut self, key: u64) -> Task<Message> {
        if self.files.is_saving(key) {
            self.status = "A save of this document is already in progress";
            return Task::none();
        }
        let Some((ticket, binding)) = self
            .workspace
            .get(key)
            .and_then(|document| document.unverified())
            .map(|publication| (publication.ticket(), publication.binding.clone()))
        else {
            return Task::none();
        };
        self.status = "Checking the file…";
        let mut check = Check {
            key,
            ticket,
            binding,
            result: Err(StoreError::Interrupted),
        };
        self.background(Action::Verified(check.clone()), move || {
            check.result = storage::observe(&Disk, &check.binding.path);
            Action::Verified(check)
        })
    }

    pub(super) fn finish_verification(&mut self, check: Check) -> Task<Message> {
        let Check {
            key,
            ticket,
            binding,
            result,
        } = check;
        let Some(document) = self.workspace.get_mut(key) else {
            return Task::none();
        };
        // A later publication has replaced or settled the one that was checked.
        let Some(version) = document
            .unverified()
            .filter(|publication| publication.ticket() == ticket)
            .map(|publication| publication.version.clone())
        else {
            return Task::none();
        };
        match result {
            Ok(Expect::Matches(found)) if found == binding.base => {
                let noted = binding.path.clone();
                let previous = document.path().map(std::path::Path::to_path_buf);
                document.written(&version, binding);
                self.status = if document.is_dirty() {
                    "Saved · newer edits are not saved yet"
                } else {
                    "Saved"
                };
                let offered = self.suggest_startup(key, previous.as_deref(), After::Stay);
                Task::batch([self.note_recent(&noted), self.settle_draft(key), offered])
            }
            Ok(observed) => {
                self.files.dialog = Some(Dialog::Conflict {
                    key,
                    after: After::Stay,
                    path: binding.path,
                    observed,
                });
                self.status = StoreError::Changed.message();
                Task::none()
            }
            Err(error) => {
                self.files.dialog = Some(Dialog::Unverified { key });
                self.status = error.message();
                Task::none()
            }
        }
    }
}
