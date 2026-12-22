//! Set as Startup Document: asked from the File menu, or offered after a save
//! put a document somewhere new, and confirmed before the one project file is
//! replaced. Nothing else ever writes it.

use super::{Action, After, Dialog, Purpose};
use crate::storage::{self, Base};
use crate::studio::build::project::same_file;
use crate::studio::welcome::Screen;
use crate::studio::welcome::entry::{self, Order};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};

const NO_PROJECT: &str = "No project is open";
const UNSAVED: &str = "Save the document before it can be the startup document";
const OUTSIDE: &str = "The document is not part of the project";
const ALREADY: &str = "That is already the startup document";
const UNREAD: &str = "The project file was not looked at";
const WRITING: &str = "Writing the project file…";
const UNKNOWN: &str = "What was written is not known · check the project file";
const SET: &str = "Startup document set";
const STAGING: &str = "Startup document set · a temporary file could not be removed";
const PENDING: &str = "Repair pending · the project file names no startup document";
const UNOFFERED: &str = "The startup document could not be offered";
const UNCHANGED: &str = "The startup document was not changed";

#[derive(Clone, Debug)]
pub enum Msg {
    /// What the change would be. A save that offers it says whether the
    /// document is the first of its project; the menu says nothing.
    Proposed(Option<bool>, Result<Option<Order>, String>),
    /// Whether a temporary file was left, or why nothing changed.
    Written(Result<bool, String>),
    /// The project file may or may not have been replaced: what is known.
    Unconfirmed(String),
}

/// What a write came to. One that reports an error claims that nothing changed
/// only while the project file on disk still shows it.
pub(super) fn answer(order: &Order, result: Result<bool, String>) -> Msg {
    let why = match result {
        Ok(staging) => return Msg::Written(Ok(staging)),
        Err(why) => why,
    };
    let held = entry::sole(order.root());
    let untouched = held.is_ok_and(|held| held.entry() != Some(order.entry()));
    let why = [why, entry::standing(order.root())].join("\n");
    if untouched {
        Msg::Written(Err(why))
    } else {
        Msg::Unconfirmed(why)
    }
}

impl Studio {
    /// Whether the project in use names no startup document, so that its first
    /// graph is proposed as one.
    pub(super) fn graphless(&self) -> bool {
        let folder = self.project_folder();
        let graphless = self.hub.graphless();
        folder.is_some_and(|folder| graphless.is_some_and(|root| folder.is_at(root)))
    }

    /// Say in an open save chooser that the graph would be proposed, only while
    /// the path it names is one the project takes.
    pub(super) fn mark_first_graph(&mut self) {
        let Some(Dialog::Browse(browser)) = &self.files.dialog else {
            return;
        };
        if !matches!(browser.purpose(), Purpose::Save { .. }) {
            return;
        }
        let named = self.graphless().then(|| browser.target().ok()).flatten();
        let said = named.is_some_and(|path| {
            let path = storage::resolve(&path).ok();
            let folder = self.project_folder();
            folder.is_some_and(|folder| path.is_some_and(|path| folder.admits(&path)))
        });
        if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
            browser.say_first_graph(said);
        }
    }

    /// The file of document `key`, when it holds all there is of it.
    fn saved_document(&self, key: u64) -> Option<(PathBuf, Base)> {
        let document = self.workspace.get(key)?;
        let pending = self.files.is_saving(key) || document.unverified().is_some();
        let binding = document.binding()?;
        (!pending && !document.is_dirty()).then(|| (binding.path.clone(), binding.base))
    }

    fn still_saved(&self, path: &Path) -> bool {
        let mut open = self.workspace.documents().iter();
        open.any(|held| {
            let there = held.path().is_some_and(|held| same_file(held, path));
            there && self.saved_document(held.key()).is_some()
        })
    }

    pub(super) fn set_startup(&mut self) -> Task<Message> {
        let Some(folder) = self.project_folder() else {
            self.status = NO_PROJECT;
            return Task::none();
        };
        let Some((path, saved)) = self.saved_document(self.workspace.active.document()) else {
            self.status = UNSAVED;
            return Task::none();
        };
        if !folder.admits(&path) {
            self.status = OUTSIDE;
            return Task::none();
        }
        self.propose_startup(folder.path().to_path_buf(), path, saved, None)
    }

    /// What a confirmed save may propose: the new place of a document that was
    /// saved elsewhere, or the first graph of a project without one. Only a
    /// save that continues nothing else asks, so no question drops what
    /// follows it; what is not asked can be read from the disk again.
    pub(super) fn suggest_startup(
        &mut self,
        key: u64,
        previous: Option<&Path>,
        after: After,
    ) -> Task<Message> {
        let (Some(folder), Some((path, saved))) = (self.project_folder(), self.saved_document(key))
        else {
            return Task::none();
        };
        let first = self.graphless();
        let moved = previous.is_some_and(|held| !same_file(held, &path));
        if !(first || moved) || !folder.admits(&path) {
            return Task::none();
        }
        if after != After::Stay {
            if first {
                self.status = PENDING;
            }
            return Task::none();
        }
        if first {
            self.hub.named_startup();
        }
        self.propose_startup(folder.path().to_path_buf(), path, saved, Some(first))
    }

    fn propose_startup(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        saved: Base,
        offered: Option<bool>,
    ) -> Task<Message> {
        let answer = move |found| Action::Startup(Msg::Proposed(offered, found));
        let lost = answer(Err(String::from(UNREAD)));
        self.background(lost, move || answer(entry::propose(&root, &path, saved)))
    }

    pub(super) fn startup_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Proposed(offered, found) => self.startup_proposed(offered, found),
            Msg::Written(Ok(staging)) => {
                self.hub.named_startup();
                self.status = if staging { STAGING } else { SET };
            }
            Msg::Written(Err(why)) => self.startup_refused(why),
            Msg::Unconfirmed(why) => self.startup_told(UNKNOWN, why),
        }
        Task::none()
    }

    fn startup_proposed(&mut self, offered: Option<bool>, found: Result<Option<Order>, String>) {
        // A question replaces no decision and interrupts no departure.
        let busy = self.files.dialog.is_some()
            || self.files.exiting
            || !self.files.discarded.is_empty()
            || self.hub.switching()
            || self.hub.screen() != Screen::Workspace;
        match (offered, found) {
            (_, Ok(Some(order))) if !busy && self.still_saved(&order.document_path()) => {
                self.files.ask(Dialog::Startup(Box::new(order)));
            }
            (None, Ok(None)) => self.status = ALREADY,
            (None, Err(why)) => self.startup_refused(why),
            (Some(true), _) => self.status = PENDING,
            (Some(false), Err(_)) => self.status = UNOFFERED,
            (_, Ok(_)) => {}
        }
    }

    fn startup_refused(&mut self, why: String) {
        self.startup_told(UNCHANGED, why);
    }

    /// Say what came of a change that is not in place, or is not known to be.
    fn startup_told(&mut self, title: &'static str, why: String) {
        self.status = title;
        self.files.notices.add(Dialog::Notice {
            title,
            message: "Check the project file and ask again.",
            path: why,
        });
    }

    /// The change that was shown was confirmed.
    pub(super) fn write_startup(&mut self, order: Order) -> Task<Message> {
        let folder = self.project_folder();
        let current = folder.is_some_and(|folder| folder.is_at(order.root()));
        if !current || !self.still_saved(&order.document_path()) {
            self.status = UNSAVED;
            return Task::none();
        }
        self.status = WRITING;
        let records = self.records();
        let lost = Msg::Unconfirmed(storage::display(&order.manifest_path()));
        self.background(Action::Startup(lost), move || {
            Action::Startup(answer(&order, entry::commit(&order, &records)))
        })
    }

    /// The question was dismissed: a project without a startup document says
    /// so.
    pub(super) fn startup_declined(&mut self, order: &Order) {
        if order.previous().is_none() {
            self.status = PENDING;
        }
    }
}
