//! The steps whose forms are not offered yet: each says where it stands and
//! leads back.

use super::steps::{leave, page, place};
use crate::studio::welcome::{Decision, Shown};
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, text};
use std::path::Path;

fn unoffered<'a>(title: &'a str, root: Option<&Path>, told: &'a str) -> Element<'a, Message> {
    let body = column![]
        .push(root.map(place))
        .push(text(told).size(13))
        .push(leave(Vec::new()))
        .spacing(10);
    page(title, body)
}

impl Studio {
    pub(super) fn new_project_page(&self) -> Element<'_, Message> {
        unoffered(
            "New Project",
            self.hub.new_parent(),
            "Creating a project is not available yet.",
        )
    }

    pub(super) fn upgrade_page(&self) -> Element<'_, Message> {
        let root = match self.hub.shown() {
            Shown::Decided(decision) => match &**decision {
                Decision::Upgrade(candidate) => Some(candidate.root()),
                _ => None,
            },
            _ => None,
        };
        unoffered(
            "Upgrade Project",
            root,
            "This engine project has documents and no project file. Upgrading it is not available yet.",
        )
    }

    pub(super) fn review_page(&self) -> Element<'_, Message> {
        let root = match self.hub.shown() {
            Shown::Decided(decision) => match &**decision {
                Decision::Review(candidate) => Some(candidate.root()),
                _ => None,
            },
            _ => None,
        };
        unoffered(
            "Review Project",
            root,
            "This engine project is reviewed before it is adopted. Adopting it is not available yet.",
        )
    }

    pub(super) fn repair_page(&self) -> Element<'_, Message> {
        let mut body = column![].spacing(10);
        if let Shown::Decided(decision) = self.hub.shown()
            && let Decision::Repair(_, refusal) = &**decision
        {
            body = body
                .push(place(refusal.path()))
                .push(text(refusal.cause().message()).size(13));
        }
        let told = "Repairing the project file is not available yet.";
        page(
            "Repair Project",
            body.push(text(told).size(13)).push(leave(Vec::new())),
        )
    }
}
