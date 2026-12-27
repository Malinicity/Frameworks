//! The dialogs of a request: looking, the decision about trust and what stopped
//! it, each with the path, the cause and what can be done.

use super::{hub, muted, press, primary, progress};
use crate::storage;
use crate::studio::trust::WARNING;
use crate::studio::view::frame;
use crate::studio::welcome::enter::TRUST_ID;
use crate::studio::welcome::{Candidate, Decision, Interrupted, Msg, Request, Shown, Step};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::Element;
use iced::widget::{Column, column, container, text};
use std::path::Path;

/// How many documents of a folder are named.
const NAMED: usize = 12;

/// What the frame of a step is filled with.
pub(super) struct Sheet<'a> {
    pub title: &'a str,
    /// What the button of the title bar sends.
    pub close: Option<Message>,
    pub body: Element<'a, Message>,
    pub left: Vec<Element<'a, Message>>,
    pub answers: Vec<Element<'a, Message>>,
    pub width: u32,
    /// Whether the body scrolls as a whole. One with parts that scroll on
    /// their own takes the height of the window instead.
    pub scrolls: bool,
}

impl<'a> Sheet<'a> {
    pub fn new(title: &'a str, body: impl Into<Element<'a, Message>>) -> Self {
        Self {
            title,
            close: Some(hub(Msg::Cancel)),
            body: body.into(),
            left: Vec::new(),
            answers: Vec::new(),
            width: frame::NARROW,
            scrolls: true,
        }
    }

    /// The answers of a step, `first` before Back.
    pub fn back(mut self, mut first: Vec<Element<'a, Message>>) -> Self {
        first.push(press("Back", Some(hub(Msg::Cancel))).into());
        self.answers = first;
        self
    }
}

/// A path in full.
pub(super) fn place<'a>(path: &Path) -> Element<'a, Message> {
    text(storage::display(path))
        .size(12)
        .wrapping(text::Wrapping::Glyph)
        .into()
}

fn retry<'a>() -> Element<'a, Message> {
    primary("Retry", Some(hub(Msg::Retry))).into()
}

impl Studio {
    pub(super) fn sheet(&self, step: Step) -> Sheet<'_> {
        match step {
            Step::Home | Step::ChooseDocument => self.decision_sheet(),
            Step::Trust => self.trust_sheet(),
            Step::Inspecting => self.progress_sheet(),
            // The form of a new project is a page, not a dialog.
            Step::Publishing | Step::New => self.publishing_sheet(),
            Step::Upgrade => self.upgrade_sheet(),
            Step::Repair => self.repair_sheet(),
            Step::Review => self.review_sheet(),
        }
    }

    fn progress_sheet(&self) -> Sheet<'_> {
        let mut body = column![].spacing(10);
        if let Some(request) = self.hub.asked() {
            body = body.push(place(request.path()));
        }
        let mut sheet = Sheet::new("Inspecting…", body.push(progress::bar()));
        sheet.answers = vec![press("Cancel", Some(hub(Msg::Cancel))).into()];
        sheet
    }

    /// Writing is not called back: neither button nor close.
    fn publishing_sheet(&self) -> Sheet<'_> {
        let mut sheet = Sheet::new("Creating the project", self.publication_body());
        sheet.close = None;
        sheet
    }

    /// The one decision. The safe choice comes first and takes the keyboard.
    fn trust_sheet(&self) -> Sheet<'_> {
        let Shown::Trust(candidate) = self.hub.shown() else {
            return Sheet::new("Trust Project", column![]).back(Vec::new());
        };
        let choices = uniform([
            primary("Open in Safe Mode", Some(hub(Msg::OpenSafe))),
            press("Trust and Open", Some(hub(Msg::TrustAndOpen))),
            press("Cancel", Some(hub(Msg::Cancel))),
        ])
        .spacing(8.0);
        let body = column![place(candidate.root()), text(WARNING).size(13)].spacing(12);
        let mut sheet = Sheet::new("Trust Project", body);
        sheet.answers = vec![container(choices).id(TRUST_ID).into()];
        sheet
    }

    /// Why a request did not end in the Workspace.
    fn decision_sheet(&self) -> Sheet<'_> {
        let asked = || self.hub.asked().map(|request| place(request.path()));
        match self.hub.shown() {
            Shown::Decided(decision) => self.decided_sheet(decision),
            Shown::Trust(_) => self.trust_sheet(),
            Shown::Refused { path, why } => Sheet::new(
                "The project could not be opened",
                column![place(path), text(*why).size(13)].spacing(10),
            )
            .back(vec![retry()]),
            Shown::Lost => {
                let body = column![].push(asked());
                Sheet::new("The folder could not be looked at", body).back(vec![retry()])
            }
            Shown::Nothing => Sheet::new("Choose a document", column![]).back(Vec::new()),
        }
    }

    fn decided_sheet<'a>(&'a self, decision: &'a Decision) -> Sheet<'a> {
        match decision {
            Decision::Rejected(refusal) => stopped(
                "The project cannot be opened",
                refusal.path(),
                refusal.cause().message(),
            ),
            Decision::Incomplete(refusal) => stopped(
                "The engine project is incomplete",
                refusal.path(),
                refusal.cause().message(),
            ),
            Decision::NoProject(path) => stopped(
                "No project here",
                path,
                String::from("The folder has no engine project and no documents."),
            ),
            Decision::Conflict(claimed) => {
                let body = claimed.iter().fold(column![].spacing(8), |body, held| {
                    let why = held.irregular().map(|held| muted(held.message()));
                    body.push(place(held.path())).push(why)
                });
                let told = "Keep one ordinary project file in the folder, then retry.";
                let body = body.push(text(told).size(13));
                Sheet::new("More than one project file", body).back(vec![retry()])
            }
            Decision::Locate(path) => {
                let replacing = match self.hub.asked() {
                    Some(Request::OpenManifest { replacing, .. }) => replacing.clone(),
                    _ => None,
                };
                let locate = primary("Locate…", Some(hub(Msg::Locate(replacing))));
                let again = press("Retry", Some(hub(Msg::Retry)));
                let told = "This is not the project file of its folder, or it is gone.";
                let body = column![place(path), text(told).size(13)].spacing(10);
                Sheet::new("Project file not found", body).back(vec![locate.into(), again.into()])
            }
            Decision::Documents(candidate) => documents(candidate),
            Decision::Partial(candidate) => incomplete_folder(candidate),
            // Only an import, or a write that failed, leaves these to be said.
            Decision::Open(candidate, _) | Decision::Bare(candidate) => native(candidate.root()),
            Decision::Recover { root, left } => self.recovery_sheet(root, *left),
            // Said at Home by a reopen: going on looks again as a request.
            Decision::Upgrade(candidate) | Decision::Review(candidate) => go_on(candidate.root()),
            Decision::Repair(candidate, _) => go_on(candidate.root()),
            Decision::Cancelled => Sheet::new("Nothing to decide", column![]).back(Vec::new()),
        }
    }

    fn recovery_sheet<'a>(&'a self, root: &Path, left: Interrupted) -> Sheet<'a> {
        let told = match left {
            Interrupted::Saves => {
                "Saves of several documents were interrupted. They may belong to any project."
            }
            Interrupted::Files => "A change of the files of this project was interrupted.",
        };
        let warning = "Recovering writes files. Nothing is written until you choose Recover.";
        let mut body = column![
            place(root),
            text(told).size(13),
            text(warning).size(13).color(theme::colors().warning),
        ]
        .spacing(10);
        if let Some(why) = self.hub.recovery_failure() {
            body = body.push(text(why).size(12).color(theme::colors().red));
        }
        let busy = self.hub.busy();
        if busy {
            body = body.push(muted("Recovering…"));
        }
        let recover = primary("Recover", (!busy).then(|| hub(Msg::Recover)));
        Sheet::new("Recovery required", body).back(vec![recover.into()])
    }
}

fn stopped<'a>(title: &'a str, path: &Path, cause: String) -> Sheet<'a> {
    let body = column![place(path), text(cause).size(13)].spacing(10);
    Sheet::new(title, body).back(vec![retry()])
}

fn go_on<'a>(root: &Path) -> Sheet<'a> {
    let told = "The project needs a step before it can be opened.";
    let next = primary("Continue", Some(hub(Msg::Retry)));
    let body = column![place(root), text(told).size(13)].spacing(10);
    Sheet::new("Not opened yet", body).back(vec![next.into()])
}

/// A folder that is already a project: it is opened as it is.
fn native<'a>(root: &Path) -> Sheet<'a> {
    let told = "This folder already has a project file. It opens as it is and nothing is migrated.";
    let request = Request::OpenFolder(root.to_path_buf());
    let open = primary("Open Project", Some(hub(Msg::Ask(request))));
    let body = column![place(root), text(told).size(13)].spacing(10);
    Sheet::new("Already a Frameworks project", body).back(vec![open.into()])
}

/// The first documents of a folder, by their place in it.
fn named<'a>(candidate: &'a Candidate, mut body: Column<'a, Message>) -> Column<'a, Message> {
    let root = candidate.root();
    for path in candidate.documents().iter().take(NAMED) {
        let inside = path
            .strip_prefix(root)
            .map_or(path.as_path(), |inside| inside);
        body = body.push(muted(storage::display(inside)));
    }
    let more = candidate.documents().len().saturating_sub(NAMED);
    if more > 0 {
        body = body.push(muted([&more.to_string(), " more"].concat()));
    }
    body
}

fn choose_document(root: &Path) -> Message {
    hub(Msg::ChooseDocument(root.to_path_buf()))
}

/// Documents of a folder that is no project: each is opened on its own.
fn documents<'a>(candidate: &'a Candidate) -> Sheet<'a> {
    let root = candidate.root();
    let told = "This folder has documents and no project. Each is opened on its own.";
    let body = column![place(root), text(told).size(13)].spacing(8);
    let open = primary("Open Document…", Some(choose_document(root)));
    Sheet::new("Choose a document", named(candidate, body)).back(vec![open.into()])
}

/// What a new project that was not finished leaves. Nothing is taken as ours.
fn incomplete_folder<'a>(candidate: &'a Candidate) -> Sheet<'a> {
    let root = candidate.root();
    let told = "The folder holds only what a new project leaves when it is not finished. Nothing in it is changed or deleted. Create the project in another location, or open a document that is there.";
    let body = column![place(root), text(told).size(13)].spacing(8);
    let new = primary("New Project", Some(hub(Msg::New)));
    let mut answers = Vec::from([new.into()]);
    if !candidate.documents().is_empty() {
        answers.push(press("Open Document…", Some(choose_document(root))).into());
    }
    answers.push(press("Retry", Some(hub(Msg::Retry))).into());
    Sheet::new("Incomplete folder", named(candidate, body)).back(answers)
}
