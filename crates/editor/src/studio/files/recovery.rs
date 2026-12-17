//! Debounced recovery drafts for dirty documents and their restoration.

use super::{Action, Dialog};
use crate::storage::{self, StoreError, draft};
use crate::studio::workspace::Document;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use std::time::Duration;

mod restore;

#[cfg(not(test))]
const DEBOUNCE: Duration = Duration::from_millis(1_500);
#[cfg(test)]
const DEBOUNCE: Duration = Duration::ZERO;

/// Draft bookkeeping for one open document.
struct Track {
    key: u64,
    file: PathBuf,
    stamp: u64,
    /// Content changed after the last snapshot taken for a draft.
    due: bool,
    /// A timer or a write is in flight.
    busy: bool,
    /// A worker may be creating the file right now.
    writing: bool,
    /// The document is gone; the file is removed once its write has landed.
    retired: bool,
}

pub(super) struct Drafts {
    folder: Option<PathBuf>,
    /// Distinguishes the drafts of this process from those of any other.
    run: u64,
    /// Held from the first draft until exit, so other editors leave ours alone.
    ownership: Option<draft::Ownership>,
    tracks: Vec<Track>,
    /// Exit has removed this process's drafts; nothing may create more.
    closed: bool,
}

impl Drafts {
    pub(super) fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            run: storage::nonce(),
            ownership: None,
            tracks: Vec::new(),
            closed: false,
        }
    }

    pub(super) fn interrupted(&mut self) {
        for track in &mut self.tracks {
            track.busy = false;
            track.writing = false;
        }
    }

    pub(super) fn is_writing(&self) -> bool {
        self.tracks.iter().any(|track| track.writing)
    }

    fn own(&mut self) -> Result<(), StoreError> {
        if let (None, Some(folder)) = (&self.ownership, &self.folder) {
            self.ownership = Some(draft::Ownership::claim(folder, self.run)?);
        }
        Ok(())
    }

    fn track(&mut self, key: u64) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|track| track.key == key)
    }

    fn owns(&self, file: &Path) -> bool {
        self.tracks.iter().any(|track| track.file == file)
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Due(u64),
    Written(u64, Result<(), StoreError>),
    Removed(Result<(), StoreError>),
    Found {
        asked: bool,
        result: Result<Vec<draft::Found>, StoreError>,
    },
    /// `bind` is true while the file the draft diverged from is unchanged.
    Checked {
        found: draft::Found,
        bind: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Recover(usize),
    KeepBoth(usize),
    Discard(usize),
}

/// Drafts offered for recovery. Discarding asks once more on the same row.
#[derive(Clone, Debug)]
pub struct Recovery {
    found: Vec<draft::Found>,
    armed: Option<usize>,
}

impl Recovery {
    pub fn found(&self) -> &[draft::Found] {
        &self.found
    }

    pub const fn armed(&self) -> Option<usize> {
        self.armed
    }
}

impl Studio {
    /// Called after every update. Compares content stamps only; a snapshot is
    /// taken once the debounce interval has passed for a dirty document.
    pub(in crate::studio) fn watch_drafts(&mut self) -> Task<Message> {
        if self.files.drafts.folder.is_none() || self.files.drafts.closed {
            return Task::none();
        }
        let mut wake = Vec::new();
        let mut settle = Vec::new();
        let mut refused = None;
        for document in self.workspace.documents() {
            let (key, stamp, dirty) = (document.key(), document.stamp(), document.is_dirty());
            let drafts = &mut self.files.drafts;
            match drafts.tracks.iter_mut().find(|track| track.key == key) {
                Some(track) if track.stamp == stamp => {}
                Some(track) => {
                    track.stamp = stamp;
                    track.due = dirty;
                    if !dirty {
                        settle.push(key);
                    } else if !track.busy {
                        track.busy = true;
                        wake.push(key);
                    }
                }
                None if dirty => {
                    if let Err(error) = drafts.own() {
                        refused = Some(error);
                        continue;
                    }
                    let Some(folder) = &drafts.folder else {
                        continue;
                    };
                    let file = folder.join(draft::file_name(drafts.run, document.id(), key));
                    drafts.tracks.push(Track {
                        key,
                        file,
                        stamp,
                        due: true,
                        busy: true,
                        writing: false,
                        retired: false,
                    });
                    wake.push(key);
                }
                None => {}
            }
        }
        if let Some(error) = refused {
            self.status = error.message();
        }
        let mut tasks = Vec::new();
        for key in wake {
            tasks.push(self.arm(key));
        }
        for key in settle {
            tasks.push(self.settle_draft(key));
        }
        Task::batch(tasks)
    }

    fn arm(&mut self, key: u64) -> Task<Message> {
        self.background(move || {
            std::thread::sleep(DEBOUNCE);
            Action::Draft(Event::Due(key))
        })
    }

    /// Remove the draft of a document that no longer has unsaved content.
    pub(super) fn settle_draft(&mut self, key: u64) -> Task<Message> {
        if self.workspace.get(key).is_some_and(Document::is_dirty) {
            return Task::none();
        }
        let Some(track) = self.files.drafts.track(key) else {
            return Task::none();
        };
        track.due = false;
        if track.busy {
            // The timer or write in flight removes the file when it lands.
            return Task::none();
        }
        let file = track.file.clone();
        self.background(move || Action::Draft(Event::Removed(draft::remove(&file))))
    }

    pub(super) fn drop_draft(&mut self, key: u64) -> Task<Message> {
        let drafts = &mut self.files.drafts;
        let Some(index) = drafts.tracks.iter().position(|track| track.key == key) else {
            return Task::none();
        };
        if let Some(track) = drafts.tracks.get_mut(index)
            && track.writing
        {
            // Removing now could run before the worker creates the file.
            track.retired = true;
            return Task::none();
        }
        let track = drafts.tracks.remove(index);
        self.background(move || Action::Draft(Event::Removed(draft::remove(&track.file))))
    }

    /// Every remaining draft belongs to a document that is clean or was
    /// explicitly discarded. Removal completes before the process ends.
    pub(super) fn drop_drafts_for_exit(&mut self) {
        self.files.drafts.closed = true;
        for track in self.files.drafts.tracks.drain(..) {
            match draft::remove(&track.file) {
                Ok(()) => {}
                // A draft that cannot be removed is offered again next start.
                Err(_kept) => {}
            }
        }
        if let Some(ownership) = self.files.drafts.ownership.take() {
            match ownership.release() {
                Ok(()) => {}
                // An unheld lock file grants nothing to anyone.
                Err(_kept) => {}
            }
        }
    }

    pub(in crate::studio) fn scan_drafts(&mut self, asked: bool) -> Task<Message> {
        let Some(folder) = self.files.drafts.folder.clone() else {
            if asked {
                self.status = "Recovery is unavailable: no user state folder was found";
            }
            return Task::none();
        };
        self.background(move || {
            Action::Draft(Event::Found {
                asked,
                result: draft::scan(&folder),
            })
        })
    }

    pub(super) fn draft_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Due(key) => self.write_draft(key),
            Event::Written(key, result) => {
                if let Err(error) = result {
                    self.status = error.message();
                }
                let dirty = self.workspace.get(key).map(Document::is_dirty);
                let Some(track) = self.files.drafts.track(key) else {
                    return Task::none();
                };
                track.busy = false;
                track.writing = false;
                if track.retired {
                    let removal = self.drop_draft(key);
                    return Task::batch([removal, self.resume_exit()]);
                }
                let resume = self.resume_exit();
                let Some(track) = self.files.drafts.track(key) else {
                    return resume;
                };
                let next = match dirty {
                    Some(true) if track.due => {
                        track.busy = true;
                        self.arm(key)
                    }
                    Some(true) => Task::none(),
                    Some(false) => self.settle_draft(key),
                    None => self.drop_draft(key),
                };
                Task::batch([next, resume])
            }
            Event::Removed(result) => {
                if let Err(error) = result {
                    self.status = error.message();
                }
                Task::none()
            }
            Event::Found { asked, result } => {
                match result {
                    Ok(mut found) => {
                        found.retain(|entry| !self.files.drafts.owns(&entry.file));
                        if found.is_empty() {
                            if asked {
                                self.status = "There are no documents to recover";
                            }
                        } else if self.files.dialog.is_none() {
                            self.files.dialog =
                                Some(Dialog::Recovery(Recovery { found, armed: None }));
                        }
                    }
                    Err(error) => self.status = error.message(),
                }
                Task::none()
            }
            Event::Checked { found, bind } => self.adopt_draft(found, bind),
        }
    }

    fn write_draft(&mut self, key: u64) -> Task<Message> {
        let document = self
            .workspace
            .get(key)
            .filter(|document| document.is_dirty());
        let Some(document) = document else {
            if let Some(track) = self.files.drafts.track(key) {
                track.busy = false;
            }
            return self.settle_draft(key);
        };
        let origin = document.binding().map(|binding| draft::Origin {
            path: binding.path.clone(),
            base: binding.base,
        });
        let snapshot = document.snapshot();
        let Some(track) = self.files.drafts.track(key) else {
            return Task::none();
        };
        track.due = false;
        match snapshot {
            Ok(document) => {
                track.writing = true;
                let file = track.file.clone();
                let draft = draft::Draft { origin, document };
                self.background(move || {
                    Action::Draft(Event::Written(key, draft::write(&file, &draft)))
                })
            }
            Err(error) => {
                track.busy = false;
                self.status = error.message();
                Task::none()
            }
        }
    }
}
