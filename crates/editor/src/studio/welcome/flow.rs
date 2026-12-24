//! What the hub is asked and what answers it: the start, the one resolution
//! that runs at a time, and the recovery that comes before it.

use super::open::{Decision, Interrupted, Records, resolve};
use super::{
    Card, Decided, Flight, PUBLISHING, Recovering, Request, Screen, Shown, Step, adopt, choose,
    create,
};
use crate::storage::recent_projects::{self, Refused, Stored};
use crate::storage::{Warning, resource_tools};
use crate::studio::files::{Action, FileCommand, Purpose};
use crate::studio::trust::{self, Consent};
use crate::studio::{Message, Studio, reference};
use iced::Task;
use iced::widget::operation;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::graph::GraphError;

pub(in crate::studio) const RECOVERING: &str = "Wait for the recovery to finish";
const UNREAD: &str = "The files of the project were not looked at";

#[derive(Clone, Debug)]
pub enum Msg {
    /// Look at what is asked for and act on what it is.
    Ask(Request),
    /// Ask again what was asked last.
    Retry,
    /// Show the hub over the Workspace.
    Home,
    /// Show the form of a new project.
    New,
    /// What the form of a new project is asked, and what answers it.
    Form(create::Msg),
    /// What an Upgrade or a Repair is asked, and what answers it.
    Choice(choose::Msg),
    /// What the review of an adoption is asked, and what answers it.
    Review(adopt::Msg),
    /// Ask for the file of a project that was not found. The root is that of
    /// the recent project whose row the answer takes.
    Locate(Option<PathBuf>),
    /// Ask where a new project is to be made.
    ChooseParent,
    /// Go Home and prepare the catalog that the review in front has none of.
    PrepareCatalog,
    /// Choose a document in a folder that has some and is no project.
    ChooseDocument(PathBuf),
    /// Go back to where the hub was asked from.
    Cancel,
    /// Go to the Workspace as it was left.
    Resume,
    /// Recover the interrupted work that was found: the user accepts the write.
    Recover,
    /// Trust the project of the decision and open it.
    TrustAndOpen,
    /// Open the project of the decision in Safe Mode: the default of the two.
    OpenSafe,
    /// The Safe Mode bar: allow the project in use. Nothing is run by it.
    TrustProject,
    /// The text that narrows the recent projects.
    Filter(String),
    /// Pin or unpin the recent project at a root.
    Pin(PathBuf, bool),
    /// Take the project at a root out of the recent ones.
    Forget(PathBuf),
    /// Replace a list that cannot be used with an empty one.
    ResetList,
    /// Whether the grant written for this session was read back.
    Confirmed(Arc<AtomicBool>, bool),
    /// What a request comes to; nothing when its worker was lost.
    Answered(u64, Option<Arc<Decision>>),
    /// The recent projects as the start read them.
    Projects(Result<recent_projects::List, Refused>),
    /// The recent projects after a change.
    Noted(Result<Stored, Refused>),
    /// The list after it was reset.
    ListReset(Result<Option<Warning>, Refused>),
    /// What was read of the folder of a recent project.
    Examined(PathBuf, Card),
}

impl Msg {
    /// Whether work reports this, and no user did it.
    pub(in crate::studio) const fn is_answer(&self) -> bool {
        matches!(
            self,
            Self::Answered(..)
                | Self::Projects(_)
                | Self::Noted(_)
                | Self::ListReset(_)
                | Self::Examined(..)
                | Self::Confirmed(..)
                | Self::Form(create::Msg::Catalog(_) | create::Msg::Done(..))
                | Self::Choice(choose::Msg::Verified(..) | choose::Msg::Written(..))
                | Self::Review(
                    adopt::Msg::Inspected(..) | adopt::Msg::Written(..) | adopt::Msg::Reported(..)
                )
        )
    }
}

/// Read, on the worker that looked, whether the root a decision may enter is
/// allowed to run.
pub(super) fn read_grant(decision: &mut Decision, preferences: Option<&Path>) {
    if let Decision::Open(candidate, _)
    | Decision::Bare(candidate)
    | Decision::Upgrade(candidate)
    | Decision::Review(candidate)
    | Decision::Repair(candidate, _) = decision
    {
        candidate.granted = trust::kept(preferences, &candidate.root);
    }
}

/// The screen a decision is shown on. A reopen only goes on by itself, so
/// whatever stops it is explained at Home.
const fn step_of(decision: &Decision, reopening: bool) -> Step {
    match decision {
        _ if reopening => Step::Home,
        Decision::Upgrade(_) => Step::Upgrade,
        Decision::Review(_) => Step::Review,
        Decision::Repair(..) => Step::Repair,
        Decision::Documents(_) => Step::ChooseDocument,
        _ => Step::Home,
    }
}

impl Studio {
    pub(in crate::studio) fn hub_message(&mut self, message: Msg) -> Task<Message> {
        // An open decision owns the interaction; answers are no interaction.
        if !message.is_answer() {
            if self.files.dialog.is_some() {
                return Task::none();
            }
            if self.hub.recovering.is_some() && !matches!(message, Msg::Filter(_)) {
                self.status = RECOVERING;
                return Task::none();
            }
            // What was confirmed is not called back, nor left behind.
            if self.hub.publishing() && !matches!(message, Msg::Filter(_)) {
                self.status = PUBLISHING;
                return Task::none();
            }
        }
        match message {
            Msg::Ask(request) => {
                self.hub.navigated();
                return self.inspect(request);
            }
            Msg::Retry => return self.inspect_again(),
            Msg::Home => {
                self.show_step(Step::Home);
                return self.refresh_cards();
            }
            Msg::New => return self.open_form(),
            Msg::PrepareCatalog => {
                let again = self.hub.asked.clone();
                self.show_step(Step::Home);
                self.hub.reinspect = again;
                let prepare = self.reference(reference::Msg::Prepare);
                return Task::batch([prepare, self.refresh_cards()]);
            }
            Msg::Form(message) => return self.form_message(message),
            Msg::Choice(message) => return self.choice_message(message),
            Msg::Review(message) => return self.adoption_message(message),
            Msg::Locate(replacing) => {
                self.hub.navigated();
                return self.locate_project(replacing);
            }
            Msg::ChooseParent => {
                self.hub.navigated();
                return self.browse(Purpose::Parent);
            }
            Msg::ChooseDocument(folder) => {
                self.files.set_folder(folder);
                return self.file_action(Action::Command(FileCommand::Open));
            }
            Msg::Cancel => {
                self.hub.navigated();
                self.hub.screen = self.hub.origin();
                self.hub.shown = Shown::Nothing;
                if self.hub.screen == Screen::Workspace {
                    return operation::focus(crate::graph::CANVAS_ID);
                }
                return self.refresh_cards();
            }
            Msg::Resume => {
                self.hub.navigated();
                self.hub.show_workspace();
                return operation::focus(crate::graph::CANVAS_ID);
            }
            Msg::Recover => return self.recover_found(),
            Msg::TrustAndOpen => return self.decide(Consent::Trust),
            Msg::OpenSafe => return self.decide(Consent::Safe),
            Msg::TrustProject => {
                if self.stranger().is_some() {
                    return self.grant_trust();
                }
            }
            Msg::Filter(text) => self.filter_projects(text),
            Msg::Pin(root, pinned) => return self.pin_project(root, pinned),
            Msg::Forget(root) => return self.forget_project(root),
            Msg::ResetList => return self.reset_projects(),
            Msg::Confirmed(session, held) => self.trust_confirmed(&session, held),
            Msg::Answered(id, decision) => return self.answered(id, decision),
            Msg::Projects(read) => return self.projects_read(read),
            Msg::Noted(written) => return self.projects_written(written),
            Msg::ListReset(reset) => return self.projects_reset(reset),
            Msg::Examined(root, card) => return self.card_read(root, card),
        }
        Task::none()
    }

    /// Show a step of the hub that nothing was looked at for.
    pub(super) fn show_step(&mut self, step: Step) {
        self.hub.navigated();
        if self.hub.screen == Screen::Workspace {
            self.hub.from_workspace = true;
        }
        self.hub.screen = Screen::Welcome(step);
        self.hub.shown = Shown::Nothing;
    }

    /// Take up what the start asked for, once nothing comes before it: the look
    /// for drafts and whatever decision it or another look puts up.
    pub(in crate::studio) fn start_up(&mut self) -> Task<Message> {
        if self.hub.scanning || self.files.dialog.is_some() {
            return Task::none();
        }
        match self.hub.startup.take() {
            Some(request) => self.inspect(request),
            None => self.open_recovered(),
        }
    }

    /// Resolve `request` away from the interface, in place of any before it.
    pub(super) fn inspect(&mut self, request: Request) -> Task<Message> {
        let Some(id) = self.hub.issued.checked_add(1) else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.hub.issued = id;
        self.hub.stop();
        if self.hub.screen == Screen::Workspace {
            self.hub.from_workspace = true;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.hub.flight = Some(Flight {
            id,
            cancel: Arc::clone(&cancel),
        });
        self.hub.screen = Screen::Welcome(Step::Inspecting);
        self.hub.shown = Shown::Nothing;
        self.hub.failure = None;
        self.hub.reinspect = None;
        self.hub.asked = Some(request.clone());
        let records = self.records();
        let lost = Action::Hub(Msg::Answered(id, None));
        let preferences = self.preferences.clone();
        self.background(lost, move || {
            let mut decision = resolve(request, &records, &cancel);
            read_grant(&mut decision, preferences.as_deref());
            Action::Hub(Msg::Answered(id, Some(Arc::new(decision))))
        })
    }

    /// Where the records of interrupted work are.
    pub(in crate::studio) fn records(&self) -> Records {
        Records {
            journals: self.files.journals().map(Path::to_path_buf),
            state: self.state_folder(),
        }
    }

    fn answered(&mut self, id: u64, decision: Option<Arc<Decision>>) -> Task<Message> {
        if self.hub.flight.as_ref().is_none_or(|held| held.id != id) {
            return Task::none();
        }
        self.hub.flight = None;
        // Whatever this look came to, a decision made for it is used up.
        let decided = self.hub.decided.take();
        let Some(decision) = decision else {
            self.hub.screen = Screen::Welcome(Step::Home);
            self.hub.shown = Shown::Lost;
            self.status = "The folder could not be looked at · try again";
            return Task::none();
        };
        self.decided(decided, Arc::unwrap_or_clone(decision))
    }

    /// Act on what a look came to.
    pub(super) fn decided(
        &mut self,
        decided: Option<Box<Decided>>,
        decision: Decision,
    ) -> Task<Message> {
        // An import of what is already a project only offers to open it.
        if let Decision::Open(candidate, _) | Decision::Bare(candidate) = &decision
            && matches!(candidate.request(), Request::ImportFolder(_))
        {
            self.hub.screen = Screen::Welcome(Step::Home);
            self.hub.shown = Shown::Decided(Box::new(decision));
            return Task::none();
        }
        match decision {
            Decision::Open(candidate, loaded) => {
                self.decide_entry(decided, candidate, Some(loaded))
            }
            Decision::Bare(candidate) => self.decide_entry(decided, candidate, None),
            Decision::Cancelled => {
                self.hub.screen = self.hub.origin();
                Task::none()
            }
            decision => {
                let reopening = matches!(self.hub.asked, Some(Request::Reopen(_)));
                self.hub.screen = Screen::Welcome(step_of(&decision, reopening));
                self.hub.shown = Shown::Decided(Box::new(decision));
                self.hub.forget_choice();
                self.hub.adoption.forget();
                Task::batch([self.choose_only(), self.inspect_adoption()])
            }
        }
    }

    /// The user accepted the recovery that was offered.
    fn recover_found(&mut self) -> Task<Message> {
        let Shown::Decided(decision) = &self.hub.shown else {
            return Task::none();
        };
        let Decision::Recover { root, left } = &**decision else {
            return Task::none();
        };
        let (root, left) = (root.clone(), *left);
        if let Some(why) = self.unrecoverable(&root, left) {
            self.status = why;
            return Task::none();
        }
        self.hub.give_up_start();
        self.hub.failure = None;
        match left {
            Interrupted::Saves => {
                self.hub.recovering = Some(Recovering::Saves);
                self.recover_sets()
            }
            Interrupted::Files => self.recover_files(root),
        }
    }

    /// Settle the change of files that was cut in `root`, which is not selected.
    fn recover_files(&mut self, root: PathBuf) -> Task<Message> {
        let Some(state) = self.state_folder() else {
            return Task::none();
        };
        let Some(id) = self.hub.issued.checked_add(1) else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.hub.issued = id;
        let project = root.clone();
        self.hub.recovering = Some(Recovering::Files { id, root });
        let lost = Action::Settled(id, Err(String::from(UNREAD)));
        self.background(lost, move || {
            Action::Settled(id, resource_tools::settled(&state, &project))
        })
    }

    /// The recovery of files `id` is over. After it the root is looked at anew.
    pub(in crate::studio) fn files_recovered(
        &mut self,
        id: u64,
        result: Result<(), String>,
    ) -> Task<Message> {
        let current = matches!(
            &self.hub.recovering,
            Some(Recovering::Files { id: held, .. }) if *held == id
        );
        if !current {
            return Task::none();
        }
        self.hub.recovering = None;
        match result {
            Ok(()) => self.inspect_again(),
            Err(why) => {
                self.project_settled(Some(why.clone()));
                self.hub.failure = Some(why);
                Task::none()
            }
        }
    }

    /// Interrupted saves were looked at: a request they stopped is asked again.
    /// What is still left stops it again.
    pub(in crate::studio) fn sets_recovered(&mut self) -> Task<Message> {
        let stopped = matches!(self.hub.screen, Screen::Welcome(_))
            && matches!(
                &self.hub.shown,
                Shown::Decided(decision) if matches!(
                    **decision,
                    Decision::Recover { left: Interrupted::Saves, .. }
                )
            );
        if matches!(self.hub.recovering, Some(Recovering::Saves)) {
            self.hub.recovering = None;
        } else if !stopped {
            return Task::none();
        }
        self.inspect_again()
    }

    /// Recovery was accepted, so a reopen is over: what follows was asked for.
    fn inspect_again(&mut self) -> Task<Message> {
        let request = match self.hub.asked.clone() {
            Some(Request::Reopen(root)) => Request::OpenFolder(root),
            Some(request) => request,
            None => return Task::none(),
        };
        self.inspect(request)
    }
}
