//! Taking an offered draft: it is claimed on disk first and opened second.

use super::{Choice, Event, State, Track};
use crate::storage::{self, Base, Disk, Fs as _, StoreError, draft, manifest};
use crate::studio::build::project::Folder;
use crate::studio::files::{Action, Dialog};
use crate::studio::welcome::RECOVERED;
use crate::studio::workspace::Binding;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::PathBuf;
use visual::document::{DocumentData, DocumentId, MAX_BYTES, decode};

const KEPT_BOTH: &str = "Recovered as a copy · no project was opened";
const OUTSIDE: &str = "Recovered unsaved work · it lies in no project";

/// The nearest folder above the file of the draft that has a project file. It
/// only reads; what is wrong with that project is said when it is opened.
fn project_of(found: &draft::Found) -> Option<PathBuf> {
    let origin = found.draft.as_ref().ok()?.origin.as_ref()?;
    let mut above = origin.path.ancestors().skip(1);
    let held = above
        .find(|folder| manifest::candidates(folder).is_ok_and(|claimed| !claimed.is_empty()))?;
    Folder::of(held).map(|folder| folder.path().to_path_buf())
}

const fn refusal(error: StoreError) -> &'static str {
    match error {
        StoreError::NotFound => "Another editor already took that recovery draft",
        StoreError::Changed => {
            "That recovery draft changed since it was listed. Open Recover again"
        }
        other => other.message(),
    }
}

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
        // Recovered work comes before anything a start asked to open.
        if !matches!(choice, Choice::Discard(_)) {
            self.hub.taking_draft();
        }
        if recovery.found.is_empty() {
            self.files.dialog = None;
        }
        let drafts = &mut self.files.drafts;
        if let Err(error) = drafts.own() {
            self.status = error.message();
            return Task::none();
        }
        let Some(folder) = &drafts.folder else {
            return Task::none();
        };
        let document = match &found.draft {
            Ok(saved) => saved.document.id,
            Err(_damaged) => DocumentId::new(0),
        };
        let file = folder.join(draft::file_name(drafts.run, document, storage::nonce()));
        drafts.claims += 1;
        match choice {
            Choice::Discard(_) => {
                let lost = Action::Draft(Event::Discarded(Err(StoreError::Interrupted)));
                self.background(lost, move || {
                    let result = draft::claim(&found, &file).and_then(|()| draft::remove(&file));
                    Action::Draft(Event::Discarded(result))
                })
            }
            Choice::KeepBoth(_) => self.claim_draft(found, file, false),
            Choice::Recover(_) => self.claim_draft(found, file, true),
        }
    }

    /// `recover` takes the draft for the place of its file and `false` keeps
    /// both, which opens no project.
    fn claim_draft(&mut self, found: draft::Found, file: PathBuf, recover: bool) -> Task<Message> {
        let lost = Action::Draft(Event::Claimed {
            found: Box::new(found.clone()),
            file: file.clone(),
            bind: false,
            ancestor: None,
            project: Err(KEPT_BOTH),
            result: Err(StoreError::Interrupted),
        });
        self.background(lost, move || {
            let result = draft::claim(&found, &file);
            let project = if recover {
                project_of(&found).ok_or(OUTSIDE)
            } else {
                Err(KEPT_BOTH)
            };
            let origin = found.draft.as_ref().ok().and_then(|d| d.origin.as_ref());
            let unchanged = origin
                .filter(|_| recover && result.is_ok())
                .and_then(|origin| {
                    let bytes = Disk.read(&origin.path, MAX_BYTES).ok()?;
                    (Base::of(&bytes) == origin.base).then_some(bytes)
                });
            let bind = unchanged.is_some();
            // A later merge is worked out against the file, never the draft.
            let ancestor = unchanged
                .and_then(|bytes| decode(std::str::from_utf8(&bytes).ok()?).ok())
                .map(Box::new);
            Action::Draft(Event::Claimed {
                found: Box::new(found),
                file,
                bind,
                ancestor,
                project,
                result,
            })
        })
    }

    pub(super) fn discarded_draft(&mut self, result: Result<(), StoreError>) {
        self.files.drafts.claims = self.files.drafts.claims.saturating_sub(1);
        self.status = match result {
            Ok(()) => "Recovery draft discarded",
            Err(error) => refusal(error),
        };
    }

    /// Open a claimed draft as a new dirty document that owns the claimed
    /// file until it is saved or discarded. Its project is asked for after.
    pub(super) fn adopt_draft(
        &mut self,
        found: draft::Found,
        file: PathBuf,
        (bind, ancestor): (bool, Option<Box<DocumentData>>),
        project: Result<PathBuf, &'static str>,
        result: Result<(), StoreError>,
    ) -> Task<Message> {
        self.files.drafts.claims = self.files.drafts.claims.saturating_sub(1);
        if let Err(error) = result {
            self.status = refusal(error);
            return Task::none();
        }
        let saved = match &found.draft {
            Ok(saved) => saved,
            Err(_damaged) => {
                self.status = StoreError::Damaged.message();
                return self.return_draft(file, found.file);
            }
        };
        let origin = saved.origin.as_ref();
        let mut name = match origin.and_then(|origin| origin.path.file_stem()) {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => String::from("Recovered"),
        };
        let binding = origin
            .filter(|_| bind)
            .filter(|origin| {
                !self.workspace.documents().iter().any(|document| {
                    document.path().is_some_and(|open| {
                        storage::compare_files(open, &origin.path) != storage::Alias::Distinct
                    })
                })
            })
            .map(|origin| Binding {
                path: origin.path.clone(),
                base: origin.base,
            });
        if binding.is_none() && origin.is_some() {
            name.push_str(" (recovered)");
        }
        match self.workspace.adopt(&saved.document, name, binding) {
            Ok(key) => {
                if let Some(document) = self.workspace.get_mut(key) {
                    document.mark_unwritten();
                    document.descends_from(ancestor.as_deref());
                    let seen = document.version();
                    self.files.drafts.tracks.push(Track {
                        key,
                        file,
                        seen,
                        due: false,
                        state: State::Idle,
                        retired: false,
                    });
                }
                self.hub.show_workspace();
                let status = match project {
                    Ok(root) => {
                        self.hub.await_recovered(root, key);
                        RECOVERED
                    }
                    Err(why) => why,
                };
                self.shown(status)
            }
            Err(error) => {
                self.status = error.message();
                self.return_draft(file, found.file)
            }
        }
    }

    /// A claim that did not become a document goes back where it was offered.
    fn return_draft(&mut self, claimed: PathBuf, original: PathBuf) -> Task<Message> {
        self.files.drafts.claims += 1;
        let lost = Action::Draft(Event::Returned(Err(StoreError::Interrupted)));
        self.background(lost, move || {
            Action::Draft(Event::Returned(draft::give_back(&claimed, &original)))
        })
    }

    pub(super) fn returned_draft(&mut self, result: Result<(), StoreError>) {
        self.files.drafts.claims = self.files.drafts.claims.saturating_sub(1);
        if let Err(error) = result {
            self.status = error.message();
        }
    }
}
