//! Choosing what to do with an offered draft, and opening it.

use super::{Choice, Event, Track};
use crate::storage::{Base, Disk, Fs as _, StoreError, draft};
use crate::studio::files::{Action, Dialog};
use crate::studio::workspace::Binding;
use crate::studio::{Message, Studio};
use iced::Task;

impl Studio {
    pub(in crate::studio::files) fn recovery_choice(&mut self, choice: Choice) -> Task<Message> {
        let Some(Dialog::Recovery(recovery)) = &mut self.files.dialog else {
            return Task::none();
        };
        let index = match choice {
            Choice::Recover(index) | Choice::KeepBoth(index) | Choice::Discard(index) => index,
        };
        if index >= recovery.found.len() {
            return Task::none();
        }
        if matches!(choice, Choice::Discard(_)) && recovery.armed != Some(index) {
            recovery.armed = Some(index);
            return Task::none();
        }
        recovery.armed = None;
        let found = recovery.found.remove(index);
        if recovery.found.is_empty() {
            self.files.dialog = None;
        }
        match choice {
            Choice::Discard(_) => {
                self.background(move || Action::Draft(Event::Removed(draft::remove(&found.file))))
            }
            Choice::KeepBoth(_) => self.adopt_draft(found, false),
            Choice::Recover(_) => self.background(move || {
                let bind = found.draft.as_ref().is_ok_and(|draft| {
                    draft.origin.as_ref().is_some_and(|origin| {
                        Disk.read(&origin.path)
                            .is_ok_and(|bytes| Base::of(&bytes) == origin.base)
                    })
                });
                Action::Draft(Event::Checked { found, bind })
            }),
        }
    }

    /// Open a draft as a new dirty document. The document owns the draft file
    /// until it is saved or discarded.
    pub(super) fn adopt_draft(&mut self, found: draft::Found, bind: bool) -> Task<Message> {
        if self.files.drafts.owns(&found.file) {
            return Task::none();
        }
        let Ok(saved) = found.draft else {
            self.status = StoreError::Damaged.message();
            return Task::none();
        };
        if let Err(error) = self.files.drafts.own() {
            self.status = error.message();
            return Task::none();
        }
        let Some(folder) = &self.files.drafts.folder else {
            return Task::none();
        };
        let origin = saved.origin.as_ref();
        let mut name = match origin.and_then(|origin| origin.path.file_stem()) {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => String::from("Recovered"),
        };
        let binding = origin
            .filter(|_| bind)
            .filter(|origin| {
                !self
                    .workspace
                    .documents()
                    .iter()
                    .any(|document| document.path() == Some(origin.path.as_path()))
            })
            .map(|origin| Binding {
                path: origin.path.clone(),
                base: origin.base,
            });
        if binding.is_none() && origin.is_some() {
            name.push_str(" (recovered)");
        }
        let run = self.files.drafts.run;
        let folder = folder.clone();
        match self.workspace.adopt(&saved.document, name, binding) {
            Ok(key) => {
                // From here on the draft belongs to this process.
                let mut file = folder.join(draft::file_name(run, saved.document.id, key));
                if let Err(error) = draft::transfer(&found.file, &file) {
                    self.status = error.message();
                    file = found.file;
                }
                if let Some(document) = self.workspace.get_mut(key) {
                    document.mark_unwritten();
                    let stamp = document.stamp();
                    self.files.drafts.tracks.push(Track {
                        key,
                        file,
                        stamp,
                        due: false,
                        busy: false,
                        writing: false,
                        retired: false,
                    });
                }
                if self.status == StoreError::Io.message() {
                    return Task::none();
                }
                self.shown("Recovered unsaved work")
            }
            Err(error) => {
                self.status = error.message();
                Task::none()
            }
        }
    }
}
