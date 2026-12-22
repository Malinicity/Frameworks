//! Upgrade and Repair: a document is chosen among the ones at hand, verified,
//! and on confirmation the folder is looked at again before the project file
//! is written.

use super::entry::{self, Order};
use super::flow::read_grant;
use super::open::{Decision, Records, resolve};
use super::{Candidate, Hub, Msg as HubMsg, Request, Screen, Shown, Step};
use crate::storage::Base;
use crate::studio::build::project::same_file;
use crate::studio::files::{Action, Dialog};
use crate::studio::trust::Consent;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::graph::GraphError;

const UNREAD: &str = "The document could not be read · choose it again";
const MOVED_ON: &str = "The folder changed after it was looked at · nothing was written";
const WRITING: &str = "Writing the project file…";
const WRITTEN: &str = "The project file was written";
const NOT_WRITTEN: &str = "The project file was not written";
const UNKNOWN: &str = "What was written is not known · Retry looks at the folder";
const STAGING: &str = "A temporary file could not be removed from the folder";
const UNCONFIRMED: &str = "The write of the project file is unconfirmed";

#[cfg(test)]
mod tests;

#[derive(Clone, Debug)]
pub enum Msg {
    Choose(PathBuf),
    /// Write for a root that is already allowed, or a repair, which grants
    /// nothing. The other consents are the buttons of the trust decision.
    Confirm,
    Verified(u64, Result<Base, String>),
    /// What a write came to; nothing when its worker was lost.
    Written(u64, Option<Arc<Outcome>>),
}

/// One confirmed write and what the folder comes to after it.
#[derive(Clone, Debug)]
pub struct Outcome {
    decision: Decision,
    /// Whether a temporary file was left, or why the write did not come through.
    result: Result<bool, Refusal>,
}

#[derive(Clone, Debug)]
enum Refusal {
    /// The folder is not as it was confirmed: no write was tried.
    Moved,
    /// The write reported an error, which may have come after it replaced the
    /// file.
    Write(String),
}

#[derive(Default)]
pub(super) struct Choice {
    chosen: Option<PathBuf>,
    /// What the chosen document held when it was verified, or why it cannot be
    /// chosen.
    verified: Option<Result<Base, String>>,
    issued: u64,
    /// The write in flight and the consent it was confirmed with.
    writing: Option<(u64, Option<Consent>)>,
    /// Why the last confirmation wrote nothing.
    note: Option<String>,
}

impl Choice {
    pub fn chosen(&self) -> Option<&Path> {
        self.chosen.as_deref()
    }

    pub const fn verified(&self) -> Option<&Result<Base, String>> {
        self.verified.as_ref()
    }

    pub const fn writing(&self) -> bool {
        self.writing.is_some()
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

impl Hub {
    pub(super) const fn choice(&self) -> &Choice {
        &self.choice
    }

    /// Say on the Upgrade in front why the user landed there.
    pub(super) fn explain_choice(&mut self, why: &str) {
        self.choice.note = Some(String::from(why));
    }

    /// Another decision is shown: what was chosen for the last one is gone.
    pub(super) fn forget_choice(&mut self) {
        let issued = self.choice.issued;
        self.choice = Choice {
            issued,
            ..Choice::default()
        };
    }

    /// The project of the Upgrade or the Repair that is in front, and whether
    /// it is a repair.
    fn choosing(&self) -> Option<(&Candidate, bool)> {
        let Shown::Decided(decision) = &self.shown else {
            return None;
        };
        match (self.screen, &**decision) {
            (Screen::Welcome(Step::Upgrade), Decision::Upgrade(found)) => Some((found, false)),
            (Screen::Welcome(Step::Repair), Decision::Repair(found, _)) => Some((found, true)),
            _ => None,
        }
    }
}

/// Whether what was confirmed is still what is there.
fn unchanged(seen: &Decision, again: &Decision) -> bool {
    let (seen, found) = match (seen, again) {
        (Decision::Upgrade(seen), Decision::Upgrade(found))
        | (Decision::Repair(seen, _), Decision::Repair(found, _)) => (seen, found),
        _ => return false,
    };
    same_file(seen.root(), found.root())
        && seen.manifest() == found.manifest()
        && seen.documents() == found.documents()
}

/// Look again, write when nothing moved, and say what the folder comes to.
fn carried(
    seen: &Decision,
    order: &Order,
    records: &Records,
    preferences: Option<&Path>,
) -> Outcome {
    let look = |request| {
        let mut decision = resolve(request, records, &AtomicBool::new(false));
        read_grant(&mut decision, preferences);
        decision
    };
    let folder = || Request::OpenFolder(order.root().to_path_buf());
    let again = look(folder());
    if !unchanged(seen, &again) {
        return Outcome {
            decision: again,
            result: Err(Refusal::Moved),
        };
    }
    let result = entry::commit(order, records).map_err(Refusal::Write);
    let decision = match result {
        Ok(_) => {
            let mut written = look(Request::OpenManifest {
                path: order.manifest_path(),
                replacing: None,
            });
            // The documents listed to confirm the write are not listed again.
            if let Decision::Open(opened, _) = &mut written
                && let Decision::Upgrade(listed) | Decision::Repair(listed, _) = again
            {
                opened.documents = listed.documents;
            }
            written
        }
        Err(_) => look(folder()),
    };
    Outcome { decision, result }
}

impl Studio {
    pub(super) fn choice_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Choose(path) => self.choose_document(path),
            Msg::Confirm => self.confirm_choice(None),
            Msg::Verified(id, result) => {
                let choice = &mut self.hub.choice;
                if choice.issued == id && choice.chosen.is_some() {
                    choice.verified = Some(result);
                }
                Task::none()
            }
            Msg::Written(id, outcome) => self.choice_written(id, outcome),
        }
    }

    /// The only document at hand is taken as chosen; it is still confirmed.
    pub(super) fn choose_only(&mut self) -> Task<Message> {
        let only = match self.hub.choosing() {
            Some((candidate, _)) => match candidate.documents() {
                [only] => Some(only.clone()),
                _ => None,
            },
            None => None,
        };
        only.map_or_else(Task::none, |path| self.choose_document(path))
    }

    fn choose_document(&mut self, path: PathBuf) -> Task<Message> {
        let Some((candidate, _)) = self.hub.choosing() else {
            return Task::none();
        };
        if self.hub.choice.writing() || !candidate.documents().contains(&path) {
            return Task::none();
        }
        let root = candidate.root().to_path_buf();
        let Ok(relative) = path.strip_prefix(&root).map(Path::to_path_buf) else {
            return Task::none();
        };
        let Some(id) = self.hub.choice.issued.checked_add(1) else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.hub.choice.issued = id;
        self.hub.choice.chosen = Some(path);
        self.hub.choice.verified = None;
        let answer = move |result| Action::Hub(HubMsg::Choice(Msg::Verified(id, result)));
        self.background(answer(Err(String::from(UNREAD))), move || {
            answer(entry::verify(&root, &relative))
        })
    }

    /// Write what was chosen. An Upgrade of a root that is not allowed yet
    /// needs the consent of its button; a Repair takes none.
    pub(super) fn confirm_choice(&mut self, consent: Option<Consent>) -> Task<Message> {
        let choice = &self.hub.choice;
        let (Some(chosen), Some(Ok(base))) = (&choice.chosen, &choice.verified) else {
            return Task::none();
        };
        let Some((candidate, repair)) = self.hub.choosing() else {
            return Task::none();
        };
        let admitted = match consent {
            Some(_) => !repair,
            None => repair || self.allowed(candidate),
        };
        if choice.writing() || !admitted {
            return Task::none();
        }
        let root = candidate.root();
        let Ok(relative) = chosen.strip_prefix(root) else {
            return Task::none();
        };
        let order = match candidate.manifest().filter(|_| repair) {
            Some(held) => Order::replace(root, held.clone(), relative, *base),
            None => Order::create(root, relative, *base),
        };
        let Shown::Decided(seen) = &self.hub.shown else {
            return Task::none();
        };
        let seen = Decision::clone(seen);
        let Some(id) = choice.issued.checked_add(1) else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.hub.choice.issued = id;
        self.hub.choice.writing = Some((id, consent));
        self.hub.choice.note = None;
        self.status = WRITING;
        let records = self.records();
        let preferences = self.preferences.clone();
        let done = move |outcome| Action::Hub(HubMsg::Choice(Msg::Written(id, outcome)));
        self.background(done(None), move || {
            let made = carried(&seen, &order, &records, preferences.as_deref());
            done(Some(Arc::new(made)))
        })
    }

    fn choice_written(&mut self, id: u64, outcome: Option<Arc<Outcome>>) -> Task<Message> {
        let consent = match self.hub.choice.writing {
            Some((held, consent)) if held == id => consent,
            _ => return Task::none(),
        };
        self.hub.choice.writing = None;
        let Some(outcome) = outcome else {
            self.hub.choice.verified = None;
            self.hub.choice.chosen = None;
            self.hub.choice.note = Some(String::from(UNKNOWN));
            self.status = UNKNOWN;
            return Task::none();
        };
        let Outcome { decision, result } = Arc::unwrap_or_clone(outcome);
        match result {
            Ok(staging) => {
                self.status = WRITTEN;
                let task = self.written_decision(consent, decision);
                if staging {
                    self.status = STAGING;
                }
                task
            }
            Err(refusal) => self.choice_refused(refusal, decision),
        }
    }

    /// What stands there now was not confirmed: it is never entered by itself.
    fn choice_refused(&mut self, refusal: Refusal, decision: Decision) -> Task<Message> {
        let (why, status) = match refusal {
            Refusal::Moved => (String::from(MOVED_ON), NOT_WRITTEN),
            Refusal::Write(why) => (why, UNCONFIRMED),
        };
        if matches!(decision, Decision::Open(..) | Decision::Bare(_)) {
            // Neither screen has a place for the reason: it is said on its own.
            self.hub.screen = Screen::Welcome(Step::Home);
            self.hub.shown = Shown::Decided(Box::new(decision));
            self.status = status;
            self.files.notice(Dialog::Notice {
                title: status,
                message: "Check the project file before going on.",
                path: why,
            });
            return Task::none();
        }
        let task = self.decided(None, decision);
        self.hub.choice.note = Some(why);
        self.status = NOT_WRITTEN;
        task
    }

    /// The project file is in place: open it as it now stands.
    fn written_decision(&mut self, consent: Option<Consent>, decision: Decision) -> Task<Message> {
        let Decision::Open(candidate, loaded) = decision else {
            return self.decided(None, decision);
        };
        self.hub.asked = Some(candidate.request().clone());
        // A repair of the project in use leaves its access as it is.
        let active = self.project_folder();
        let held = active.is_some_and(|folder| folder.is_at(candidate.root()));
        let kept = held.then(|| match self.stranger() {
            Some(_) => Consent::Safe,
            None => Consent::Granted,
        });
        match consent.or(kept) {
            Some(consent) => self.enter_project(candidate, Some(loaded), consent),
            None => self.decided(None, Decision::Open(candidate, loaded)),
        }
    }
}
