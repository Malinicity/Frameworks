//! Import Godot Project: one reading of an engine project becomes a plan that is
//! reviewed, its options are chosen, and on confirmation it is written.

use super::open::Decision;
use super::{Candidate, Hub, Msg as HubMsg, Screen, Shown, Step};
use crate::storage::Disk;
use crate::studio::files::{Action, Dialog};
use crate::studio::trust::Consent;
use crate::studio::{Message, Studio};
use commit::{Adopted, Order, Outcome, Stopped};
use iced::Task;
use plan::{Options, Plan};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use visual::graph::GraphError;

mod commit;
mod plan;
mod report;

pub use commit::Pending;

/// Rows of the inventory on one page.
pub(super) const PAGE: usize = 50;

const WRITING: &str = "Writing the project files…";
const ADOPTED: &str = "Project adopted";
const UNREPORTED: &str = "Project adopted. Migration report was not written.";
const REPORTED: &str = "Migration report written";
const STAGING: &str = "A temporary file could not be removed from the folder";
const NOTHING: &str = "Nothing was written";
const MOVED_ON: &str = "The folder changed after it was reviewed · nothing was written";
const UNKNOWN: &str = "What was written is not known · Retry looks at the folder";
const APPEARED: &str = "A document appeared after the review, so nothing was adopted or written. Upgrade the project with it.";
const CANCELLED: &str = "The inspection was cancelled";
const LOST: &str = "The worker that was looking at the project was lost";

#[derive(Clone, Debug)]
pub enum Msg {
    /// A first document, against registering without one.
    Workspace(bool),
    Skeletons(bool),
    Report(bool),
    /// The page of the inventory to show.
    Page(usize),
    /// Write for a root that is already allowed. The other consents are the
    /// buttons of the trust decision.
    Confirm,
    /// What the inspection came to; nothing when its worker was lost.
    Inspected(u64, Option<Arc<Result<Plan, String>>>),
    Written(u64, Option<Arc<Outcome>>),
    Reported(u64, Option<Result<bool, String>>),
}

/// The plan in front and what was chosen for it.
pub(super) struct Held {
    pub plan: Arc<Plan>,
    pub options: Options,
    pub page: usize,
}

impl Held {
    fn new(plan: Arc<Plan>, options: Options) -> Self {
        Self {
            options: plan.fitted(options),
            plan,
            page: 0,
        }
    }

    pub fn pages(&self) -> usize {
        self.plan.rows().len().div_ceil(PAGE).max(1)
    }
}

#[derive(Default)]
pub(super) struct Adoption {
    issued: u64,
    looking: Option<(u64, Arc<AtomicBool>)>,
    /// The publication in flight and the consent it was confirmed with.
    writing: Option<(u64, Option<Consent>)>,
    /// The retry of a report in flight.
    reporting: Option<(u64, Pending)>,
    held: Option<Held>,
    /// Why there is no plan.
    failed: Option<String>,
    /// Why the last confirmation wrote nothing.
    note: Option<String>,
    stopped: Option<Box<Stopped>>,
}

impl Adoption {
    pub const fn held(&self) -> Option<&Held> {
        self.held.as_ref()
    }

    pub fn failed(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    pub fn stopped(&self) -> Option<&Stopped> {
        self.stopped.as_deref()
    }

    pub const fn writing(&self) -> bool {
        self.writing.is_some()
    }

    /// Whether a publication or the retry of a report is writing.
    pub const fn busy(&self) -> bool {
        self.writing.is_some() || self.reporting.is_some()
    }

    /// The user went elsewhere while the project was being read.
    pub(super) fn abandon(&mut self) {
        if let Some((_, cancel)) = self.looking.take() {
            cancel.store(true, Ordering::Release);
            self.failed = Some(String::from(CANCELLED));
        }
    }

    /// Another decision is shown: what was reviewed for the last one is gone.
    pub(super) fn forget(&mut self) {
        self.abandon();
        self.held = None;
        self.failed = None;
        self.note = None;
        self.stopped = None;
    }

    fn issue(&mut self) -> Option<u64> {
        self.issued = self.issued.checked_add(1)?;
        Some(self.issued)
    }
}

impl Hub {
    pub(super) const fn adoption(&self) -> &Adoption {
        &self.adoption
    }

    /// The engine project of the review that is in front.
    pub(super) fn reviewing(&self) -> Option<&Candidate> {
        match (&self.shown, self.screen) {
            (Shown::Decided(decision), Screen::Welcome(Step::Review)) => match &**decision {
                Decision::Review(found) => Some(found),
                _ => None,
            },
            _ => None,
        }
    }
}

fn review(message: Msg) -> Action {
    Action::Hub(HubMsg::Review(message))
}

impl Studio {
    /// Read the project of the review in front, away from the interface.
    pub(super) fn inspect_adoption(&mut self) -> Task<Message> {
        let Some(candidate) = self.hub.reviewing() else {
            return Task::none();
        };
        let root = candidate.root().to_path_buf();
        let Some(id) = self.hub.adoption.issue() else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.hub.adoption.looking = Some((id, Arc::clone(&cancel)));
        let store = self.build.store.clone();
        let lost = review(Msg::Inspected(id, None));
        self.background(lost, move || {
            let catalog = commit::catalog(store.as_deref(), &cancel);
            let found = Plan::inspect(&root, catalog.as_ref(), &cancel);
            review(Msg::Inspected(id, Some(Arc::new(found))))
        })
    }

    pub(super) fn adoption_message(&mut self, message: Msg) -> Task<Message> {
        let adoption = &mut self.hub.adoption;
        match message {
            Msg::Workspace(on) => self.choose(|options| options.workspace = on),
            Msg::Skeletons(on) => self.choose(|options| options.skeletons = on),
            Msg::Report(on) => self.choose(|options| options.report = on),
            Msg::Page(page) => {
                if let Some(held) = &mut adoption.held {
                    held.page = page.min(held.pages().saturating_sub(1));
                }
            }
            Msg::Confirm => return self.confirm_adoption(None),
            Msg::Inspected(id, found) => self.inspected(id, found),
            Msg::Written(id, outcome) => return self.adoption_written(id, outcome),
            Msg::Reported(id, result) => self.report_retried(id, result),
        }
        Task::none()
    }

    fn choose(&mut self, change: impl FnOnce(&mut Options)) {
        if let Some(held) = &mut self.hub.adoption.held {
            let mut options = held.options;
            change(&mut options);
            held.options = held.plan.fitted(options);
        }
    }

    fn inspected(&mut self, id: u64, found: Option<Arc<Result<Plan, String>>>) {
        let adoption = &mut self.hub.adoption;
        if adoption
            .looking
            .as_ref()
            .is_none_or(|(held, _)| *held != id)
        {
            return;
        }
        adoption.looking = None;
        match found.map(Arc::unwrap_or_clone) {
            Some(Ok(plan)) => {
                let options = plan.initial();
                adoption.held = Some(Held::new(Arc::new(plan), options));
            }
            Some(Err(why)) => adoption.failed = Some(why),
            None => adoption.failed = Some(String::from(LOST)),
        }
    }

    /// Write what was reviewed. A root that is not allowed yet needs the consent
    /// of its button.
    pub(super) fn confirm_adoption(&mut self, consent: Option<Consent>) -> Task<Message> {
        let Some(candidate) = self.hub.reviewing() else {
            return Task::none();
        };
        if consent.is_none() && !self.allowed(candidate) {
            return Task::none();
        }
        let adoption = &self.hub.adoption;
        let Some(held) = &adoption.held else {
            return Task::none();
        };
        if adoption.busy() || adoption.stopped.is_some() || held.plan.unfit(held.options).is_some()
        {
            return Task::none();
        }
        let order = Order {
            seen: Arc::clone(&held.plan),
            options: held.options,
            records: self.records(),
            store: self.build.store.clone(),
            preferences: self.preferences.clone(),
        };
        let Some(id) = self.hub.adoption.issue() else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.hub.adoption.writing = Some((id, consent));
        self.hub.adoption.note = None;
        self.status = WRITING;
        let lost = review(Msg::Written(id, None));
        self.background(lost, move || {
            let outcome = commit::adopt(&Disk, &order);
            review(Msg::Written(id, Some(Arc::new(outcome))))
        })
    }

    fn adoption_written(&mut self, id: u64, outcome: Option<Arc<Outcome>>) -> Task<Message> {
        let consent = match self.hub.adoption.writing {
            Some((held, consent)) if held == id => consent,
            _ => return Task::none(),
        };
        self.hub.adoption.writing = None;
        let adoption = &mut self.hub.adoption;
        let Some(outcome) = outcome else {
            adoption.held = None;
            adoption.failed = Some(String::from(UNKNOWN));
            self.status = UNKNOWN;
            return Task::none();
        };
        match Arc::unwrap_or_clone(outcome) {
            Outcome::Left(decision) => {
                let task = self.folder_left(*decision);
                self.status = MOVED_ON;
                return task;
            }
            Outcome::Replanned(plan, differing) => {
                let chosen = adoption.held.as_ref();
                let options = chosen.map_or_else(|| plan.initial(), |held| held.options);
                adoption.held = Some(Held::new(plan, options));
                adoption.note = Some(
                    [
                        "Changed since it was reviewed: ",
                        &differing.join(", "),
                        ". Nothing was written. Review it and confirm again.",
                    ]
                    .concat(),
                );
                self.status = MOVED_ON;
            }
            Outcome::Refused(why) => {
                adoption.note = Some(why);
                self.status = NOTHING;
            }
            Outcome::Stopped(stopped) => {
                self.status = stopped.title;
                adoption.stopped = Some(stopped);
            }
            Outcome::Adopted(adopted) => return self.enter_adopted(consent, *adopted),
        }
        Task::none()
    }

    /// The folder is not one to adopt anymore. A project that another wrote is
    /// only offered: it is never entered by itself.
    fn folder_left(&mut self, decision: Decision) -> Task<Message> {
        if matches!(decision, Decision::Open(..) | Decision::Bare(_)) {
            self.hub.adoption.forget();
            self.hub.screen = Screen::Welcome(Step::Home);
            self.hub.shown = Shown::Decided(Box::new(decision));
            return Task::none();
        }
        let appeared = matches!(decision, Decision::Upgrade(_));
        let task = self.decided(None, decision);
        if appeared {
            self.hub.explain_choice(APPEARED);
        }
        task
    }

    fn enter_adopted(&mut self, consent: Option<Consent>, adopted: Adopted) -> Task<Message> {
        let Adopted {
            decision,
            pending,
            staging_left,
        } = adopted;
        self.hub.adoption.forget();
        // Entering says more when it has to, such as a grant that was not saved.
        self.status = ADOPTED;
        let task = match (decision, consent) {
            (Decision::Open(candidate, loaded), Some(consent)) => {
                self.hub.asked = Some(candidate.request().clone());
                self.enter_project(candidate, Some(loaded), consent)
            }
            (Decision::Bare(candidate), Some(consent)) => {
                self.hub.asked = Some(candidate.request().clone());
                self.enter_project(candidate, None, consent)
            }
            (decision, _) => {
                if let Decision::Open(candidate, _) | Decision::Bare(candidate) = &decision {
                    self.hub.asked = Some(candidate.request().clone());
                }
                self.decided(None, decision)
            }
        };
        if staging_left {
            self.status = STAGING;
        }
        if let Some(pending) = pending {
            self.status = UNREPORTED;
            self.files.notice(Dialog::Report(Box::new(pending)));
        }
        task
    }

    /// Write the report that is still pending, and nothing else.
    pub(in crate::studio) fn retry_report(&mut self, pending: Pending) -> Task<Message> {
        let Some(id) = self.hub.adoption.issue() else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.hub.adoption.reporting = Some((id, pending.clone()));
        let lost = review(Msg::Reported(id, None));
        self.background(lost, move || {
            let result = commit::write_report(&Disk, &pending);
            review(Msg::Reported(id, Some(result)))
        })
    }

    fn report_retried(&mut self, id: u64, result: Option<Result<bool, String>>) {
        let reporting = &mut self.hub.adoption.reporting;
        let Some((_, mut pending)) = reporting.take_if(|(held, _)| *held == id) else {
            return;
        };
        match result {
            Some(Ok(staging_left)) => {
                self.status = if staging_left { STAGING } else { REPORTED };
            }
            failed => {
                let why = match failed {
                    Some(Err(why)) => why,
                    _ => String::from("The worker that was writing it was lost"),
                };
                pending.failed(why);
                self.status = UNREPORTED;
                self.files.notice(Dialog::Report(Box::new(pending)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
