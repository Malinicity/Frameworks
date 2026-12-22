//! The steps of a request: looking, the decision about trust and what stopped
//! it, each with the path, the cause and what can be done.

use super::{hub, muted, press, primary};
use crate::storage;
use crate::studio::trust::WARNING;
use crate::studio::welcome::enter::TRUST_ID;
use crate::studio::welcome::{Candidate, Decision, Interrupted, Msg, Request, Shown};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, column, container, row, scrollable, text};
use iced::{Element, Fill};
use std::path::Path;

/// How many documents of a folder are named.
const NAMED: usize = 12;

/// A centred panel that scrolls when the window is short.
pub(super) fn page<'a>(title: &'a str, body: Column<'a, Message>) -> Element<'a, Message> {
    let panel = container(column![text(title).size(22), body].spacing(14))
        .padding(20)
        .max_width(640)
        .width(Fill)
        .style(theme::panel);
    scrollable(container(panel).center_x(Fill).padding(16))
        .width(Fill)
        .height(Fill)
        .into()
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

/// The buttons of a step, `first` before Back.
pub(super) fn leave<'a>(first: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let buttons = first
        .into_iter()
        .fold(row![].spacing(8), |all, one| all.push(one));
    buttons
        .push(press("Back", Some(hub(Msg::Cancel))))
        .wrap()
        .into()
}

impl Studio {
    pub(super) fn progress_page(&self) -> Element<'_, Message> {
        let mut body = column![].spacing(10);
        if let Some(request) = self.hub.asked() {
            body = body.push(place(request.path()));
        }
        let cancel = press("Cancel", Some(hub(Msg::Cancel)));
        page("Inspecting…", body.push(cancel))
    }

    /// The one decision. The safe choice comes first and takes the keyboard.
    pub(super) fn trust_page(&self) -> Element<'_, Message> {
        let Shown::Trust(candidate) = self.hub.shown() else {
            return page("Trust Project", column![leave(Vec::new())]);
        };
        let choices = row![
            primary("Open in Safe Mode", Some(hub(Msg::OpenSafe))),
            press("Trust and Open", Some(hub(Msg::TrustAndOpen))),
            press("Cancel", Some(hub(Msg::Cancel))),
        ]
        .spacing(8);
        let body = column![
            place(candidate.root()),
            text(WARNING).size(13),
            container(choices.wrap()).id(TRUST_ID),
        ]
        .spacing(12);
        page("Trust Project", body)
    }

    /// Why a request did not end in the Workspace.
    pub(super) fn decision_page(&self) -> Element<'_, Message> {
        let asked = || self.hub.asked().map(|request| place(request.path()));
        match self.hub.shown() {
            Shown::Decided(decision) => self.decided_page(decision),
            Shown::Trust(_) => self.trust_page(),
            Shown::Refused { path, why } => page(
                "The project could not be opened",
                column![place(path), text(*why).size(13), leave(vec![retry()])].spacing(10),
            ),
            Shown::Lost => {
                let body = column![].push(asked());
                page(
                    "The folder could not be looked at",
                    body.push(leave(vec![retry()])).spacing(10),
                )
            }
            Shown::Nothing => page("Choose a document", column![leave(Vec::new())]),
        }
    }

    fn decided_page<'a>(&'a self, decision: &'a Decision) -> Element<'a, Message> {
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
                page(
                    "More than one project file",
                    body.push(leave(vec![retry()])),
                )
            }
            Decision::Locate(path) => {
                let replacing = match self.hub.asked() {
                    Some(crate::studio::welcome::Request::OpenManifest { replacing, .. }) => {
                        replacing.clone()
                    }
                    _ => None,
                };
                let locate = primary("Locate…", Some(hub(Msg::Locate(replacing))));
                let told = "This is not the project file of its folder, or it is gone.";
                let body = column![
                    place(path),
                    text(told).size(13),
                    leave(vec![locate.into(), retry()]),
                ]
                .spacing(10);
                page("Project file not found", body)
            }
            Decision::Documents(candidate) => documents(candidate),
            Decision::Partial(candidate) => incomplete_folder(candidate),
            // Only an import, or a write that failed, leaves these to be said.
            Decision::Open(candidate, _) | Decision::Bare(candidate) => native(candidate.root()),
            Decision::Recover { root, left } => self.recovery_page(root, *left),
            // Said at Home by a reopen: going on looks again as a request.
            Decision::Upgrade(candidate) | Decision::Review(candidate) => go_on(candidate.root()),
            Decision::Repair(candidate, _) => go_on(candidate.root()),
            Decision::Cancelled => page("Nothing to decide", column![leave(Vec::new())]),
        }
    }

    fn recovery_page<'a>(&'a self, root: &Path, left: Interrupted) -> Element<'a, Message> {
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
            text(warning).size(13).color(theme::colors().accent),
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
        page("Recovery required", body.push(leave(vec![recover.into()])))
    }
}

fn stopped<'a>(title: &'a str, path: &Path, cause: String) -> Element<'a, Message> {
    let body = column![place(path), text(cause).size(13), leave(vec![retry()])].spacing(10);
    page(title, body)
}

fn go_on<'a>(root: &Path) -> Element<'a, Message> {
    let told = "The project needs a step before it can be opened.";
    let next = primary("Continue", Some(hub(Msg::Retry)));
    let body = column![place(root), text(told).size(13), leave(vec![next.into()])].spacing(10);
    page("Not opened yet", body)
}

/// A folder that is already a project: it is opened as it is.
fn native<'a>(root: &Path) -> Element<'a, Message> {
    let told = "This folder already has a project file. It opens as it is and nothing is migrated.";
    let request = Request::OpenFolder(root.to_path_buf());
    let open = primary("Open Project", Some(hub(Msg::Ask(request))));
    let body = column![place(root), text(told).size(13), leave(vec![open.into()])].spacing(10);
    page("Already a Frameworks project", body)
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

fn choose_document<'a>(root: &Path) -> Element<'a, Message> {
    let choose = hub(Msg::ChooseDocument(root.to_path_buf()));
    primary("Open Document…", Some(choose)).into()
}

/// Documents of a folder that is no project: each is opened on its own.
fn documents<'a>(candidate: &'a Candidate) -> Element<'a, Message> {
    let root = candidate.root();
    let told = "This folder has documents and no project. Each is opened on its own.";
    let body = column![place(root), text(told).size(13)].spacing(8);
    let buttons = vec![choose_document(root)];
    page(
        "Choose a document",
        named(candidate, body).push(leave(buttons)),
    )
}

/// What a new project that was not finished leaves. Nothing is taken as ours.
fn incomplete_folder<'a>(candidate: &'a Candidate) -> Element<'a, Message> {
    let root = candidate.root();
    let told = "The folder holds only what a new project leaves when it is not finished. Nothing in it is changed or deleted. Create the project in another location, or open a document that is there.";
    let body = column![place(root), text(told).size(13)].spacing(8);
    let new = primary("New Project", Some(hub(Msg::New)));
    let mut buttons = Vec::from([new.into()]);
    if !candidate.documents().is_empty() {
        buttons.push(choose_document(root));
    }
    buttons.push(retry());
    page(
        "Incomplete folder",
        named(candidate, body).push(leave(buttons)),
    )
}
