//! Upgrade and Repair: the root, the project file that would be written, the
//! choice of its startup document and the buttons that confirm it.

use super::steps::{page, place};
use super::{hub, muted, press, primary};
use crate::access::button;
use crate::storage::{self, manifest};
use crate::studio::trust::WARNING;
use crate::studio::welcome::choose::Msg as Choose;
use crate::studio::welcome::{Candidate, Decision, Msg, Shown};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::Element;
use iced::widget::{Column, column, row, text};
use std::path::Path;

fn inside(root: &Path, path: &Path) -> String {
    storage::display(path.strip_prefix(root).map_or(path, |inside| inside))
}

fn alert<'a>(told: &'a str) -> Element<'a, Message> {
    text(told).size(12).color(theme::colors().red).into()
}

impl Studio {
    /// The documents at hand, what was found of the chosen one and the way to
    /// open one on its own.
    fn selector<'a>(&'a self, candidate: &'a Candidate) -> Column<'a, Message> {
        let choice = self.hub.choice();
        let root = candidate.root();
        let free = !choice.writing();
        let mut body = column![text("Startup document").size(13)].spacing(4);
        for path in candidate.documents() {
            let chosen = choice.chosen() == Some(path.as_path());
            let pick = free.then(|| hub(Msg::Choice(Choose::Choose(path.clone()))));
            let shown = button(text(inside(root, path)).size(13))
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
        let open = free.then(|| hub(Msg::ChooseDocument(root.to_path_buf())));
        body.push(press("Open Document…", open))
    }

    /// Whether what was chosen can be confirmed.
    fn confirmable(&self) -> bool {
        let choice = self.hub.choice();
        matches!(choice.verified(), Some(Ok(_))) && !choice.writing()
    }

    fn cancel_choice<'a>(&self) -> Element<'a, Message> {
        let free = !self.hub.choice().writing();
        press("Cancel", free.then(|| hub(Msg::Cancel))).into()
    }

    pub(super) fn upgrade_page(&self) -> Element<'_, Message> {
        let candidate = match self.hub.shown() {
            Shown::Decided(decision) => match &**decision {
                Decision::Upgrade(candidate) => Some(candidate),
                _ => None,
            },
            _ => None,
        };
        let Some(candidate) = candidate else {
            return page("Upgrade Project", column![self.cancel_choice()]);
        };
        let root = candidate.root();
        let told = "This engine project has documents and no project file.";
        let mut body = column![
            place(root),
            text(told).size(13),
            text("Project file to write").size(13),
            place(&root.join(manifest::folder_name(root))),
            self.selector(candidate),
        ]
        .spacing(8);
        let ready = self.confirmable();
        let mut buttons = row![].spacing(8);
        if self.allowed(candidate) {
            let confirm = ready.then(|| hub(Msg::Choice(Choose::Confirm)));
            buttons = buttons.push(primary("Upgrade and Open", confirm));
        } else {
            body = body.push(text(WARNING).size(13));
            let safe = ready.then(|| hub(Msg::OpenSafe));
            let trusted = ready.then(|| hub(Msg::TrustAndOpen));
            buttons = buttons
                .push(primary("Upgrade and Open in Safe Mode", safe))
                .push(press("Upgrade, Trust and Open", trusted));
        }
        let buttons = buttons.push(self.cancel_choice()).wrap();
        page("Upgrade Project", body.push(buttons))
    }

    pub(super) fn repair_page(&self) -> Element<'_, Message> {
        let found = match self.hub.shown() {
            Shown::Decided(decision) => match &**decision {
                Decision::Repair(candidate, refusal) => Some((candidate, refusal)),
                _ => None,
            },
            _ => None,
        };
        let Some((candidate, refusal)) = found else {
            return page("Repair Project", column![self.cancel_choice()]);
        };
        let mut body = column![place(candidate.root())].spacing(8);
        if let Some(held) = candidate.manifest() {
            let none = || String::from("None");
            let previous = held.entry().map_or_else(none, storage::display);
            body = body
                .push(text("Project file to replace").size(13))
                .push(place(held.path()))
                .push(text("Current startup document").size(13))
                .push(muted(previous));
        }
        body = body
            .push(place(refusal.path()))
            .push(text(refusal.cause().message()).size(13));
        let free = !self.hub.choice().writing();
        let retry = press("Retry", free.then(|| hub(Msg::Retry)));
        let mut buttons = row![].spacing(8);
        if candidate.documents().is_empty() {
            let told =
                "No document can be chosen. Restore the file outside the editor, then retry.";
            body = body.push(text(told).size(13));
        } else {
            body = body
                .push(self.selector(candidate))
                .push(muted("Repairing grants no permission to run the project."));
            let confirm = self
                .confirmable()
                .then(|| hub(Msg::Choice(Choose::Confirm)));
            buttons = buttons.push(primary("Repair", confirm));
        }
        let buttons = buttons.push(retry).push(self.cancel_choice()).wrap();
        page("Repair Project", body.push(buttons))
    }
}
