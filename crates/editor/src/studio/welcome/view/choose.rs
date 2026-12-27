//! Upgrade and Repair: the root, the project file that would be written, the
//! choice of its startup document and the buttons that confirm it.

use super::steps::{Sheet, place};
use super::{hub, muted, press, primary};
use crate::access::button;
use crate::storage::{self, manifest};
use crate::studio::trust::WARNING;
use crate::studio::view::frame;
use crate::studio::welcome::choose::Msg as Choose;
use crate::studio::welcome::{Candidate, Decision, Msg, Shown};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{Column, column, text};
use iced::{Element, Fill};
use std::path::Path;

/// Upgrade has a button on the left and three answers. In the sans serif of a
/// Linux system they do not fit on one row of the narrow width.
const UPGRADE_WIDTH: u32 = frame::NARROW + 60;

fn inside(root: &Path, path: &Path) -> String {
    storage::display(path.strip_prefix(root).map_or(path, |inside| inside))
}

fn alert<'a>(told: &'a str) -> Element<'a, Message> {
    text(told).size(12).color(theme::colors().red).into()
}

impl Studio {
    /// The documents at hand and what was found of the chosen one.
    fn selector<'a>(&'a self, candidate: &'a Candidate) -> Column<'a, Message> {
        let choice = self.hub.choice();
        let root = candidate.root();
        let free = !choice.writing();
        let mut body = column![].spacing(4);
        for path in candidate.documents() {
            let chosen = choice.chosen() == Some(path.as_path());
            let pick = free.then(|| hub(Msg::Choice(Choose::Choose(path.clone()))));
            let shown = button(text(inside(root, path)).size(13))
                .width(Fill)
                .padding([4, 10])
                .style(if chosen {
                    theme::selected
                } else {
                    theme::control
                })
                .on_press_maybe(pick);
            body = body.push(shown);
        }
        if let Some(path) = choice.chosen() {
            body = body.push(muted(["Chosen: ", &inside(root, path)].concat()));
        }
        body = body.push(match (choice.chosen(), choice.verified()) {
            (None, _) => muted("Choose the document the project opens.").into(),
            (Some(_), None) => muted("Checking the document…").into(),
            (Some(_), Some(Ok(_))) => Element::from(muted(
                "Only the project file is written, naming this document. Nothing else is created or changed.",
            )),
            (Some(_), Some(Err(why))) => alert(why),
        });
        if !free {
            body = body.push(muted("Writing the project file…"));
        }
        if let Some(why) = choice.note() {
            body = body.push(alert(why));
        }
        body
    }

    /// The way to open a document of the folder on its own.
    fn open_document<'a>(&self, root: &Path) -> Element<'a, Message> {
        let free = !self.hub.choice().writing();
        let open = free.then(|| hub(Msg::ChooseDocument(root.to_path_buf())));
        press("Open Document…", open).into()
    }

    /// Whether what was chosen can be confirmed.
    fn confirmable(&self) -> bool {
        let choice = self.hub.choice();
        matches!(choice.verified(), Some(Ok(_))) && !choice.writing()
    }

    /// The sheet of a choice, which is not left while it is being written.
    fn choice_sheet<'a>(&self, title: &'a str, body: Column<'a, Message>) -> Sheet<'a> {
        let free = !self.hub.choice().writing();
        let mut sheet = Sheet::new(title, body);
        sheet.close = free.then(|| hub(Msg::Cancel));
        sheet
    }

    fn cancel_choice<'a>(&self) -> Element<'a, Message> {
        let free = !self.hub.choice().writing();
        press("Cancel", free.then(|| hub(Msg::Cancel))).into()
    }

    pub(super) fn upgrade_sheet(&self) -> Sheet<'_> {
        const TITLE: &str = "Upgrade Project";
        let candidate = match self.hub.shown() {
            Shown::Decided(decision) => match &**decision {
                Decision::Upgrade(candidate) => Some(candidate),
                _ => None,
            },
            _ => None,
        };
        let Some(candidate) = candidate else {
            let mut sheet = self.choice_sheet(TITLE, column![]);
            sheet.answers = vec![self.cancel_choice()];
            return sheet;
        };
        let root = candidate.root();
        let told = "This engine project has documents and no project file.";
        let mut body = column![
            place(root),
            text(told).size(13),
            frame::field(
                "Project file to write",
                place(&root.join(manifest::folder_name(root))),
            ),
            frame::field("Startup document", self.selector(candidate)),
        ]
        .spacing(8);
        let ready = self.confirmable();
        let mut answers = Vec::new();
        if self.allowed(candidate) {
            let confirm = ready.then(|| hub(Msg::Choice(Choose::Confirm)));
            answers.push(primary("Upgrade and Open", confirm).into());
        } else {
            body = body.push(text(WARNING).size(13));
            let safe = ready.then(|| hub(Msg::OpenSafe));
            let trusted = ready.then(|| hub(Msg::TrustAndOpen));
            answers.push(primary("Upgrade and Open in Safe Mode", safe).into());
            answers.push(press("Upgrade, Trust and Open", trusted).into());
        }
        answers.push(self.cancel_choice());
        let mut sheet = self.choice_sheet(TITLE, body);
        sheet.left = vec![self.open_document(root)];
        sheet.width = UPGRADE_WIDTH;
        sheet.answers = answers;
        sheet
    }

    pub(super) fn repair_sheet(&self) -> Sheet<'_> {
        const TITLE: &str = "Repair Project";
        let found = match self.hub.shown() {
            Shown::Decided(decision) => match &**decision {
                Decision::Repair(candidate, refusal) => Some((candidate, refusal)),
                _ => None,
            },
            _ => None,
        };
        let Some((candidate, refusal)) = found else {
            let mut sheet = self.choice_sheet(TITLE, column![]);
            sheet.answers = vec![self.cancel_choice()];
            return sheet;
        };
        let mut body = column![place(candidate.root())].spacing(8);
        if let Some(held) = candidate.manifest() {
            let none = || String::from("None");
            let previous = held.entry().map_or_else(none, storage::display);
            body = body
                .push(frame::field("Project file to replace", place(held.path())))
                .push(frame::field("Current startup document", muted(previous)));
        }
        body = body
            .push(place(refusal.path()))
            .push(text(refusal.cause().message()).size(13));
        let free = !self.hub.choice().writing();
        let again = free.then(|| hub(Msg::Retry));
        let mut answers = Vec::new();
        if candidate.documents().is_empty() {
            let told =
                "No document can be chosen. Restore the file outside the editor, then retry.";
            body = body.push(text(told).size(13));
            answers.push(primary("Retry", again).into());
        } else {
            // As wide as the rows of the list over it.
            let open = uniform([self.open_document(candidate.root())]).fill();
            let chooser = self.selector(candidate).push(open);
            body = body
                .push(frame::field("Startup document", chooser))
                .push(muted("Repairing grants no permission to run the project."));
            let confirm = self
                .confirmable()
                .then(|| hub(Msg::Choice(Choose::Confirm)));
            answers.push(primary("Repair", confirm).into());
            answers.push(press("Retry", again).into());
        }
        answers.push(self.cancel_choice());
        let mut sheet = self.choice_sheet(TITLE, body);
        sheet.answers = answers;
        sheet
    }
}
