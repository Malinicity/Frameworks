//! Debounced recovery drafts for dirty documents.
//!
//! Each tracked draft has at most one operation in flight. Writes and
//! removals of a file are therefore ordered: a removal requested earlier can
//! never delete a draft written later.

use super::{Action, Dialog};
use crate::storage::{self, StoreError, draft};
use crate::studio::workspace::{Document, Version};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::PathBuf;
use std::time::Duration;
use visual::document::DocumentData;

mod restore;

#[cfg(not(test))]
const DEBOUNCE: Duration = Duration::from_millis(1_500);
#[cfg(test)]
const DEBOUNCE: Duration = Duration::ZERO;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Idle,
    /// The debounce timer is running.
    Waiting,
    /// A worker may be creating or replacing the file.
    Writing,
    /// A worker may be removing the file.
    Removing,
}

/// The draft of one open document.
struct Track {
    key: u64,
    file: PathBuf,
    /// The document state this track last reacted to.
    seen: Version,
    /// Content changed after the last snapshot taken for a draft.
    due: bool,
    state: State,
    /// The document is gone; the file is removed and the track dropped.
    retired: bool,
}

pub(super) struct Drafts {
    pub(super) folder: Option<PathBuf>,
    /// Distinguishes the drafts of this process from those of any other.
    run: u64,
    /// Held from the first draft until exit, so other editors leave ours alone.
    ownership: Option<draft::Ownership>,
    tracks: Vec<Track>,
    /// Claims of abandoned drafts whose workers have not reported yet.
    claims: usize,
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
            claims: 0,
            closed: false,
        }
    }

    /// Whether a worker may still create, move or remove a draft file.
    pub(super) fn is_busy(&self) -> bool {
        self.claims > 0
            || self
                .tracks
                .iter()
                .any(|track| matches!(track.state, State::Writing | State::Removing))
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
}

#[derive(Clone, Debug)]
pub enum Event {
    Due(u64),
    Written(u64, Result<(), StoreError>),
    Removed(u64, Result<(), StoreError>),
    Found {
        asked: bool,
        result: Result<draft::Scan, StoreError>,
    },
    /// An abandoned draft was moved to `file`, or could not be. `bind` is true
    /// while the file the draft diverged from is unchanged, and `ancestor` is
    /// then what that file holds, if it decodes. `project` is the project that
    /// file lies in, or why none is opened.
    Claimed {
        found: Box<draft::Found>,
        file: PathBuf,
        bind: bool,
        ancestor: Option<Box<DocumentData>>,
        project: Result<PathBuf, &'static str>,
        result: Result<(), StoreError>,
    },
    Discarded(Result<(), StoreError>),
    /// A claim that could not be opened went back to its former name, or not.
    Returned(Result<(), StoreError>),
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
    more: usize,
}

impl Recovery {
    pub fn found(&self) -> &[draft::Found] {
        &self.found
    }

    pub const fn armed(&self) -> Option<usize> {
        self.armed
    }

    /// Drafts on disk beyond the ones listed here.
    pub const fn more(&self) -> usize {
        self.more
    }
}

impl Studio {
    /// Whether a draft that was taken has not arrived yet.
    pub(in crate::studio) fn claiming_drafts(&self) -> bool {
        self.files.drafts.claims > 0
    }

    /// Called after every update. Compares document versions without
    /// allocating; a snapshot is taken only once the debounce has passed.
    pub(in crate::studio) fn watch_drafts(&mut self) -> Task<Message> {
        if self.files.drafts.folder.is_none() || self.files.drafts.closed {
            return Task::none();
        }
        let mut wake = Vec::new();
        let mut settle = Vec::new();
        let mut refused = None;
        for document in self.workspace.documents() {
            let (key, dirty) = (document.key(), document.is_dirty());
            let drafts = &mut self.files.drafts;
            match drafts.tracks.iter_mut().find(|track| track.key == key) {
                Some(track) if document.is_at(&track.seen) => {}
                Some(track) => {
                    document.record(&mut track.seen);
                    track.due = dirty;
                    // An operation in flight re-evaluates the track when it lands.
                    match (dirty, track.state) {
                        (true, State::Idle) => {
                            track.state = State::Waiting;
                            wake.push(key);
                        }
                        (false, State::Idle) => settle.push(key),
                        _ => {}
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
                        seen: document.version(),
                        due: true,
                        state: State::Waiting,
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
        let due = Action::Draft(Event::Due(key));
        self.background(due.clone(), move || {
            std::thread::sleep(DEBOUNCE);
            due
        })
    }

    fn remove_draft_file(&mut self, key: u64) -> Task<Message> {
        let Some(track) = self.files.drafts.track(key) else {
            return Task::none();
        };
        track.state = State::Removing;
        let file = track.file.clone();
        let lost = Action::Draft(Event::Removed(key, Err(StoreError::Interrupted)));
        self.background(lost, move || {
            Action::Draft(Event::Removed(key, draft::remove(&file)))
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
        match track.state {
            State::Idle => self.remove_draft_file(key),
            _ => Task::none(),
        }
    }

    /// Retire the draft of a document that has left the workspace.
    pub(super) fn drop_draft(&mut self, key: u64) -> Task<Message> {
        let Some(track) = self.files.drafts.track(key) else {
            return Task::none();
        };
        track.retired = true;
        match track.state {
            State::Idle | State::Waiting => self.remove_draft_file(key),
            State::Writing | State::Removing => Task::none(),
        }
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
        let lost = Action::Draft(Event::Found {
            asked,
            result: Err(StoreError::Interrupted),
        });
        self.background(lost, move || {
            Action::Draft(Event::Found {
                asked,
                result: draft::scan(&folder),
            })
        })
    }

    pub(super) fn draft_event(&mut self, event: Event) -> Task<Message> {
        let next = match event {
            Event::Due(key) => self.write_draft(key),
            Event::Written(key, result) => {
                if let Err(error) = result {
                    self.status = error.message();
                }
                self.draft_landed(key, false)
            }
            Event::Removed(key, result) => {
                if let Err(error) = result {
                    self.status = error.message();
                }
                self.draft_landed(key, true)
            }
            Event::Found { asked, result } => {
                self.offer_drafts(asked, result);
                Task::none()
            }
            Event::Claimed {
                found,
                file,
                bind,
                ancestor,
                project,
                result,
            } => self.adopt_draft(*found, file, (bind, ancestor), project, result),
            Event::Discarded(result) => {
                self.discarded_draft(result);
                Task::none()
            }
            Event::Returned(result) => {
                self.returned_draft(result);
                Task::none()
            }
        };
        Task::batch([next, self.resume_exit()])
    }

    fn offer_drafts(&mut self, asked: bool, result: Result<draft::Scan, StoreError>) {
        self.hub.scanned();
        match result {
            Ok(scan) => {
                if scan.unreadable > 0 {
                    self.status = "Some entries in the recovery folder could not be read";
                }
                if scan.found.is_empty() {
                    if asked && scan.unreadable == 0 {
                        self.status = "There are no documents to recover";
                    }
                } else if self.files.dialog.is_none() {
                    self.files.dialog = Some(Dialog::Recovery(Recovery {
                        found: scan.found,
                        armed: None,
                        more: scan.more,
                    }));
                }
            }
            Err(error) => self.status = error.message(),
        }
    }

    /// Decide what a track needs now that its write or removal has reported.
    fn draft_landed(&mut self, key: u64, removed: bool) -> Task<Message> {
        let dirty = self.workspace.get(key).map(Document::is_dirty);
        let Some(track) = self.files.drafts.track(key) else {
            return Task::none();
        };
        track.state = State::Idle;
        let gone = track.retired || dirty.is_none();
        match dirty {
            _ if gone && removed => {
                self.files.drafts.tracks.retain(|track| track.key != key);
                Task::none()
            }
            _ if gone => self.remove_draft_file(key),
            Some(true) if track.due || removed => {
                track.state = State::Waiting;
                self.arm(key)
            }
            Some(false) if !removed => self.settle_draft(key),
            _ => Task::none(),
        }
    }

    fn write_draft(&mut self, key: u64) -> Task<Message> {
        match self.files.drafts.track(key) {
            Some(track) if track.state == State::Waiting => track.state = State::Idle,
            _ => return Task::none(),
        }
        let document = self
            .workspace
            .get(key)
            .filter(|document| document.is_dirty());
        let Some(document) = document else {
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
                track.state = State::Writing;
                let file = track.file.clone();
                let draft = draft::Draft { origin, document };
                let lost = Action::Draft(Event::Written(key, Err(StoreError::Interrupted)));
                self.background(lost, move || {
                    Action::Draft(Event::Written(key, draft::write(&file, &draft)))
                })
            }
            Err(error) => {
                self.status = error.message();
                Task::none()
            }
        }
    }
}
