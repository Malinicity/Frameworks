//! Entering a project that a request found, and leaving the one in use.

use super::{Candidate, Decided, RECOVERED, Request, Screen, Shown, Step};
use crate::storage::{Loaded, StoreError};
use crate::studio::build::project::{Folder, same_file};
use crate::studio::files::{After, Dialog, NO_FIELD_ID};
use crate::studio::settings::HELD;
use crate::studio::trust::{Consent, SAFE_MODE};
use crate::studio::{Message, Studio};
use iced::Task;
use iced::advanced::widget::operation::{focusable, scope};
use iced::advanced::widget::{Id, operate};
use iced::widget::operation;
use std::path::PathBuf;

const OUTSIDE: &str = "The document of the project is not part of it";
const UNDECIDED: &str = "Trust this project, or open it in Safe Mode";
/// What holds the buttons of the decision, the safe one first.
pub(super) const TRUST_ID: &str = "frameworks-trust";

/// Give the keyboard to the safe choice of the decision about a project.
fn focus_safe() -> Task<Message> {
    let first = operate(scope(Id::new(TRUST_ID), focusable::focus_next()));
    operation::focus(NO_FIELD_ID).chain(first)
}

impl Studio {
    /// Ask for the project a recovered document lies in, as the start screen
    /// does, once every draft taken has arrived. The one in use stays.
    pub(super) fn open_recovered(&mut self) -> Task<Message> {
        if self.claiming_drafts() {
            return Task::none();
        }
        let Some(root) = self.hub.ask_recovered() else {
            return Task::none();
        };
        let active = self.project_folder();
        if active.is_some_and(|held| held.is_at(&root)) {
            return Task::none();
        }
        self.inspect(Request::OpenFolder(root))
    }

    /// The one decision, in front of entering. A root that was allowed opens at
    /// once, a reopen without that grant opens in Safe Mode, and anything else
    /// asks once. Nothing is written before the answer.
    pub(super) fn decide_entry(
        &mut self,
        decided: Option<Box<Decided>>,
        candidate: Candidate,
        loaded: Option<Box<Loaded>>,
    ) -> Task<Message> {
        // A grant is read anew each time; only what the user chose is carried.
        let chosen = decided
            .filter(|held| held.consent != Consent::Granted && held.covers(&candidate))
            .map(|held| held.consent);
        if let Some(consent) = chosen {
            return self.enter_project(candidate, loaded, consent);
        }
        if self.allowed(&candidate) {
            self.enter_project(candidate, loaded, Consent::Granted)
        } else if matches!(candidate.request(), Request::Reopen(_)) {
            self.enter_project(candidate, loaded, Consent::Safe)
        } else {
            self.hub.screen = Screen::Welcome(Step::Trust);
            self.hub.shown = Shown::Trust(Box::new(candidate));
            self.status = UNDECIDED;
            focus_safe()
        }
    }

    /// Whether both the grant a worker read and the one in memory allow the
    /// root. Reads no disk, for the view.
    pub(super) fn allowed(&self, candidate: &Candidate) -> bool {
        let mut trusted = self.prefs.trusted.iter();
        candidate.granted && trusted.any(|held| same_file(held, candidate.root()))
    }

    /// Look again with the decision made: what was decided about is entered
    /// only if it is still what is there.
    pub(super) fn decide(&mut self, consent: Consent) -> Task<Message> {
        // The same buttons of an Upgrade or an adoption also confirm what it
        // writes.
        if self.hub.screen == Screen::Welcome(Step::Upgrade) {
            return self.confirm_choice(Some(consent));
        }
        if self.hub.screen == Screen::Welcome(Step::Review) {
            return self.confirm_adoption(Some(consent));
        }
        if self.hub.screen != Screen::Welcome(Step::Trust) {
            return Task::none();
        }
        let Shown::Trust(seen) = &self.hub.shown else {
            return Task::none();
        };
        let seen = Candidate::clone(seen);
        let request = seen.request.clone();
        self.hub.decided = Some(Box::new(Decided { consent, seen }));
        self.inspect(request)
    }

    /// Whether the decision about a project is what takes the keyboard.
    pub(in crate::studio) fn asks_trust(&self) -> bool {
        self.hub.screen == Screen::Welcome(Step::Trust)
            && self.files.dialog.is_none()
            && self.menu.is_none()
    }

    /// Take the project a request found into the editor: the document it
    /// declares, or none when it has no documents. Every way into a project
    /// ends here, the publications of new, adopted and upgraded ones included,
    /// with the decision that was made about it.
    pub(in crate::studio) fn enter_project(
        &mut self,
        candidate: Candidate,
        loaded: Option<Box<Loaded>>,
        consent: Consent,
    ) -> Task<Message> {
        let root = candidate.root().to_path_buf();
        let Some(folder) = Folder::of(&root) else {
            return self.entry_refused(root, StoreError::Moved.message());
        };
        let active = self.project_folder();
        let same = active
            .as_ref()
            .is_some_and(|held| folder.is_at(held.path()));
        if active.is_some() && !same {
            return self.switch_project(candidate, consent);
        }
        if !same && self.resources.busy() {
            return self.entry_refused(root, HELD);
        }
        // Only what the look already listed: a project without a document to
        // read was walked and has none.
        let listed = candidate.documents().len();
        let listed = (listed > 0 || loaded.is_none()).then_some(listed);
        let integrated = match &loaded {
            Some(loaded) if !folder.admits(&loaded.path) => Err(OUTSIDE),
            Some(loaded) => self.integrate(loaded, Some(&folder)),
            None => Ok(Task::none()),
        };
        let opened = match integrated {
            Ok(opened) => opened,
            Err(why) => {
                let path = loaded.map_or(root, |loaded| loaded.path);
                return self.entry_refused(path, why);
            }
        };
        if let Some(loaded) = &loaded {
            self.show_body(loaded.document.id);
        }
        let unkept = if same {
            None
        } else {
            self.choose_project(Some(root.clone()))
        };
        self.files.set_folder(root.clone());
        let declared = candidate.manifest();
        let graphless = declared.is_some_and(|held| held.entry().is_none());
        self.hub.graphless = graphless.then(|| root.clone());
        self.hub.show_workspace();
        // The access of this session is settled before anything can act on it.
        self.withhold(consent != Consent::Granted);
        let recovered = self.hub.entered_recovered(&folder);
        let recovered = recovered.filter(|key| self.workspace.get(*key).is_some());
        // The project in use keeps showing what it showed, and recovered work
        // stays in front of what its project opens.
        let shown = if let Some(key) = recovered {
            self.workspace.activate(key);
            self.shown(RECOVERED)
        } else if loaded.is_some() || same {
            Task::none()
        } else {
            let shown = self.shown("Project ready");
            self.hub.bare = true;
            shown
        };
        if let Some(why) = unkept {
            self.status = why;
        }
        let replacing = match candidate.request() {
            Request::OpenManifest { replacing, .. } => replacing.as_deref(),
            _ => None,
        };
        self.hub.recents.count(&root, listed);
        let noted = self.note_opening(root, replacing);
        let granted = match consent {
            Consent::Trust => self.grant_trust(),
            Consent::Safe => {
                self.status = SAFE_MODE;
                Task::none()
            }
            Consent::Granted => Task::none(),
        };
        let focus = operation::focus(crate::graph::CANVAS_ID);
        Task::batch([opened, shown, focus, noted, granted])
    }

    /// Show why at Home, with the request kept to be asked again.
    fn entry_refused(&mut self, path: PathBuf, why: &'static str) -> Task<Message> {
        self.hub.screen = Screen::Welcome(Step::Home);
        self.hub.shown = Shown::Refused { path, why };
        self.status = why;
        Task::none()
    }

    /// Ask for the project in use to be closed, and look at what was asked
    /// again once it is, with its decision. Both are given up if closing is
    /// refused or cancelled.
    fn switch_project(&mut self, candidate: Candidate, consent: Consent) -> Task<Message> {
        // The documents being decided about are shown behind the decision.
        self.hub.show_workspace();
        self.hub.entering = Some(candidate.request.clone());
        self.hub.decided = Some(Box::new(Decided {
            consent,
            seen: candidate,
        }));
        let closing = self.close_project();
        let asking = matches!(
            self.files.dialog,
            Some(Dialog::Unsaved {
                after: After::Project,
                ..
            })
        );
        if !asking {
            self.hub.abandon_switch();
        }
        closing
    }

    /// The project in use was closed: Home, with what else is open kept for
    /// Resume Workspace, or on to the project that waited for this.
    pub(in crate::studio) fn project_closed(&mut self) -> Task<Message> {
        self.hub.from_workspace = false;
        self.hub.screen = Screen::Welcome(Step::Home);
        self.hub.shown = Shown::Nothing;
        match self.hub.entering.take() {
            Some(request) => self.inspect(request),
            None => self.refresh_cards(),
        }
    }
}
