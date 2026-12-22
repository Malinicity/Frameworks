//! Save All for the documents that already have a file: one publication of
//! the whole set, and the report of a set an earlier run left unfinished.

use super::save::Flight;
use super::{Action, After, Dialog};
use crate::storage::journal::{self, Change, Recovered, SetResult};
use crate::storage::{self, Disk, StoreError};
use crate::studio::build::project::same_file;
use crate::studio::workspace::{Binding, Document, Version};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use visual::document::DocumentData;
use visual::graph::GraphError;

const WAITING: &str = "A save was interrupted · File > Recover Interrupted Saves";
const UNCHECKED: &str = "Interrupted saves could not be checked";

/// One document taking part, as it was when the set was started.
/// What is known of the saves an earlier run left unfinished.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Unfinished {
    /// Not looked at, or there is no state folder to look in.
    #[default]
    Unlooked,
    Nothing,
    Waiting,
    /// The folder could not be looked at, so there may be some.
    Unknown,
    /// Being finished now.
    Recovering,
}

impl Unfinished {
    /// Whether there is something the user can ask to be finished.
    pub const fn offered(self) -> bool {
        matches!(self, Self::Waiting | Self::Unknown)
    }
}

#[derive(Clone, Debug)]
struct Member {
    key: u64,
    version: Version,
    path: PathBuf,
}

/// What recovery found that the user has not been shown yet. One notice is in
/// front of them at a time, and none replaces a decision they are taking.
#[derive(Default)]
pub(super) struct Notices(std::collections::VecDeque<Dialog>);

impl Notices {
    /// Said once nothing else is being asked.
    pub(super) fn add(&mut self, notice: Dialog) {
        self.0.push_back(notice);
    }
}

impl super::Files {
    /// Ask `dialog` once nothing else is being asked, for work outside the files.
    pub(in crate::studio) fn notice(&mut self, dialog: Dialog) {
        self.notices.add(dialog);
    }

    /// Whether a migration report still waits to be written, of the project at
    /// `left` or of any. One queued behind another decision is put in front, so
    /// that leaving cannot drop it unseen.
    pub(super) fn report_waits(&mut self, left: Option<&Path>) -> bool {
        let waits = |held: &Dialog| match held {
            Dialog::Report(pending) => left.is_none_or(|root| same_file(pending.root(), root)),
            _ => false,
        };
        if self.dialog.as_ref().is_some_and(waits) {
            return true;
        }
        let at = self.notices.0.iter().position(waits);
        let Some(report) = at.and_then(|at| self.notices.0.remove(at)) else {
            return false;
        };
        // Another notice comes back after it; any other dialog is asked anew.
        if let Some(shown @ (Dialog::Notice { .. } | Dialog::Unproven { .. })) = self.dialog.take()
        {
            self.notices.0.push_front(shown);
        }
        self.ask(report);
        true
    }

    /// A report in front goes back to wait before another decision takes its
    /// place, so that it is not dropped unseen.
    pub(super) fn keep_report(&mut self) {
        let report = self
            .dialog
            .take_if(|held| matches!(held, Dialog::Report(_)));
        if let Some(report) = report {
            self.notices.0.push_front(report);
        }
    }

    /// Show the next waiting notice, if nothing else is being asked.
    pub(super) fn next_notice(&mut self) {
        if self.dialog.is_none()
            && let Some(notice) = self.notices.0.pop_front()
        {
            self.ask(notice);
        }
    }
}

#[derive(Clone, Debug)]
pub struct SetReceipt {
    operation: u64,
    members: Vec<Member>,
    result: SetResult,
}

struct Job {
    base: storage::Base,
    data: DocumentData,
}

fn run(journals: &Path, members: &[Member], jobs: Vec<Job>) -> SetResult {
    let mut changes = Vec::new();
    for (member, job) in members.iter().zip(jobs) {
        let prepared =
            storage::admit_format(&Disk, &member.path, job.base, job.data.schema(), false)
                .and_then(|()| visual::document::encode(&job.data).map_err(StoreError::Format));
        match prepared {
            Ok(text) => changes.push(Change {
                path: member.path.clone(),
                bytes: text.into_bytes(),
                expect: job.base,
            }),
            Err(error) => {
                return SetResult::Refused {
                    path: member.path.clone(),
                    error,
                };
            }
        }
    }
    journal::publish(&Disk, journals, &changes)
}

impl Studio {
    /// Start publishing every modified document that has a file as one set.
    /// `None` if fewer than two do: a single file needs no journal.
    pub(in crate::studio) fn save_set(
        &mut self,
        takes_part: impl Fn(u64) -> bool,
    ) -> Option<Task<Message>> {
        let journals = self.files.journals.clone()?;
        let mut members = Vec::new();
        let mut jobs = Vec::new();
        for document in self.workspace.documents() {
            let Some(path) = document.path().filter(|_| document.is_dirty()) else {
                continue;
            };
            let key = document.key();
            if !takes_part(key) {
                continue;
            }
            if document.unverified().is_some() || self.files.is_saving(key) {
                continue;
            }
            let Some(base) = document.expected_base() else {
                continue;
            };
            let data = match document.snapshot() {
                Ok(data) => data,
                Err(error) => {
                    self.status = error.message();
                    return Some(Task::none());
                }
            };
            members.push(Member {
                key,
                version: document.version(),
                path: path.to_path_buf(),
            });
            jobs.push(Job { base, data });
        }
        if members.len() < 2 {
            return None;
        }
        let Some(operation) = self.files.next_operation() else {
            self.status = GraphError::Exhausted.message();
            return Some(Task::none());
        };
        for member in &members {
            let flight = Flight::new(operation, member.key, member.path.clone());
            self.files.saving.push(flight);
        }
        self.status = "Saving modified documents…";
        let first = members.first()?.path.clone();
        let mut receipt = SetReceipt {
            operation,
            members,
            result: SetResult::Refused {
                path: first,
                error: StoreError::Interrupted,
            },
        };
        Some(self.background(Action::SavedSet(receipt.clone()), move || {
            receipt.result = run(&journals, &receipt.members, jobs);
            Action::SavedSet(receipt)
        }))
    }

    pub(super) fn finish_set(&mut self, receipt: SetReceipt) -> Task<Message> {
        let saving = &mut self.files.saving;
        let before = saving.len();
        saving.retain(|flight| !flight.belongs_to(receipt.operation));
        if saving.len() == before {
            return Task::none();
        }
        let members = receipt.members;
        match receipt.result {
            SetResult::Committed(bases) => {
                let tasks = self.settle_members(&members, bases);
                self.status = "Saved";
                // Documents without a file, or edited meanwhile, are still left.
                let more = self.workspace.documents().iter().any(Document::is_dirty);
                let next = if more { self.save_all() } else { Task::none() };
                Task::batch([tasks, next])
            }
            SetResult::Incomplete {
                published,
                path,
                error,
            } => {
                let tasks = self.settle_members(&members, published);
                self.status = "Only some documents were saved";
                self.files.ask(Dialog::Notice {
                    title: "Only some documents were saved",
                    message: error.message(),
                    path: storage::display(&path),
                });
                tasks
            }
            SetResult::Refused { path, error } => {
                let culprit = members.iter().find(|member| member.path == path);
                match (culprit, error) {
                    // Both have a decision of their own, asked by the ordinary
                    // save of that document. Nothing has been written yet.
                    (Some(member), StoreError::Changed | StoreError::OlderFormat) => {
                        self.save(member.key, After::SaveAll)
                    }
                    _ => {
                        self.status = error.message();
                        self.files.ask(Dialog::Notice {
                            title: "No document was saved",
                            message: error.message(),
                            path: storage::display(&path),
                        });
                        Task::none()
                    }
                }
            }
        }
    }

    fn settle_members(&mut self, members: &[Member], bases: Vec<storage::Base>) -> Task<Message> {
        let mut tasks = Vec::new();
        for (member, base) in members.iter().zip(bases) {
            let Some(document) = self.workspace.get_mut(member.key) else {
                continue;
            };
            let path = member.path.clone();
            document.written(&member.version, Binding { path, base });
            tasks.push(self.note_recent(&member.path));
            tasks.push(self.settle_draft(member.key));
        }
        Task::batch(tasks)
    }

    pub(in crate::studio) const fn unfinished_saves(&self) -> Unfinished {
        self.files.unfinished
    }

    /// Look, changing nothing, for sets an earlier run was stopped during.
    pub(in crate::studio) fn look_for_sets(&mut self) -> Task<Message> {
        let Some(journals) = self.files.journals.clone() else {
            return Task::none();
        };
        let lost = Action::Pending(Err(StoreError::Interrupted));
        self.background(lost, move || Action::Pending(journal::pending(&journals)))
    }

    pub(super) fn sets_found(&mut self, found: Result<bool, StoreError>) {
        self.files.unfinished = match found {
            Ok(false) => Unfinished::Nothing,
            Ok(true) => {
                // Said once: a look after a recovery leaves what it reported.
                if self.files.unfinished == Unfinished::Unlooked {
                    self.status = WAITING;
                }
                Unfinished::Waiting
            }
            Err(error) => {
                self.status = UNCHECKED;
                if let Some(journals) = &self.files.journals {
                    self.files.notices.0.push_back(Dialog::Notice {
                        title: UNCHECKED,
                        message: error.message(),
                        path: storage::display(journals),
                    });
                }
                Unfinished::Unknown
            }
        };
    }

    /// Finish, in the background, the sets the user asked to recover.
    pub(in crate::studio) fn recover_sets(&mut self) -> Task<Message> {
        let Some(journals) = self.files.journals.clone() else {
            return Task::none();
        };
        if self.files.unfinished == Unfinished::Recovering {
            return Task::none();
        }
        self.files.unfinished = Unfinished::Recovering;
        // A worker that is lost has looked at nothing.
        let lost = Action::Journals(Vec::from([Recovered::Unlisted {
            folder: journals.clone(),
            error: StoreError::Interrupted,
        }]));
        self.background(lost, move || {
            Action::Journals(journal::recover(&Disk, &journals))
        })
    }

    pub(super) fn report_sets(&mut self, outcomes: Vec<Recovered>) {
        for outcome in outcomes {
            let outcome = match outcome {
                Recovered::Unproven {
                    journal,
                    files,
                    seal,
                } => {
                    self.status = "An interrupted save needs your decision";
                    let ask = Dialog::Unproven {
                        journal,
                        files,
                        seal,
                    };
                    self.files.notices.0.push_back(ask);
                    continue;
                }
                other => other,
            };
            let (title, message, path) = match outcome {
                Recovered::Completed(_) => {
                    self.status = "A save that was interrupted has been finished";
                    continue;
                }
                Recovered::Adopted(_) => {
                    self.status = "An interrupted save was finished because you allowed it";
                    continue;
                }
                Recovered::Conflicted { path, kept } => {
                    let message = if kept.is_empty() {
                        "A file was changed after the save was interrupted. It was left as it is."
                    } else {
                        "A file was changed after the save was interrupted. It was left as it is, and the content that was not saved is kept in a .tmp file next to it."
                    };
                    ("An interrupted save could not be finished", message, path)
                }
                Recovered::Deferred { path, error } => (
                    "An interrupted save is still waiting to be finished",
                    error.message(),
                    path,
                ),
                Recovered::Unreadable(path) => (
                    "An interrupted save could not be read",
                    "Its record is damaged, so no file was changed.",
                    path,
                ),
                Recovered::Foreign(path) => (
                    "An interrupted save was not finished",
                    "Its record names files that a save would not replace, so no file was changed.",
                    path,
                ),
                // Asked about above, before this match.
                Recovered::Unproven { journal: path, .. } => (
                    "An interrupted save needs your decision",
                    "This editor did not write its record.",
                    path,
                ),
                Recovered::Unlisted { folder, error } => (UNCHECKED, error.message(), folder),
                Recovered::Remaining { folder, .. } => (
                    "There are more interrupted saves to check",
                    "Only the first 64 were looked at. Recover again to look at the others.",
                    folder,
                ),
            };
            self.status = title;
            self.files.notices.0.push_back(Dialog::Notice {
                title,
                message,
                path: storage::display(&path),
            });
        }
    }
}
