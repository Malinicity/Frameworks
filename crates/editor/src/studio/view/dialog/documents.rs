//! Open Recent and Revert to Saved.

use super::{Buttons, LIST_HEIGHT, card, message_text};
use crate::storage;
use crate::studio::files::{Control, Question, RecentChoice, RecentList};
use crate::studio::trust::Question as Asked;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill};
use std::path::{Path, PathBuf};

fn recent_row(list: &RecentList, index: usize, buttons: Buttons) -> Option<Element<'_, Message>> {
    let item = list.items().get(index)?;
    let name = match item.path.file_stem() {
        Some(stem) => stem.to_string_lossy().into_owned(),
        None => String::new(),
    };
    let mut content = column![
        text(name).size(13),
        text(storage::display(&item.path))
            .size(11)
            .color(theme::colors().muted)
            .wrapping(text::Wrapping::Glyph),
    ]
    .spacing(4);
    let mut actions = row![].spacing(8);
    if item.available {
        actions = actions.push(buttons.primary("Open", Control::Recent(RecentChoice::Open(index))));
    } else {
        content = content.push(
            text("Not found. It may have been moved, renamed or be on a disconnected drive.")
                .size(11)
                .color(theme::colors().red),
        );
    }
    actions = actions.push(buttons.secondary(
        "Remove from list",
        Control::Recent(RecentChoice::Remove(index)),
    ));
    Some(
        container(content.push(actions))
            .padding(10)
            .width(Fill)
            .style(|_| theme::surface(theme::colors().dock))
            .into(),
    )
}

pub(super) fn recent(list: &RecentList, buttons: Buttons) -> Element<'_, Message> {
    let mut rows = column![].spacing(6);
    for index in 0..list.items().len() {
        if let Some(item) = recent_row(list, index, buttons) {
            rows = rows.push(item);
        }
    }
    let mut body = column![].spacing(12);
    if list.items().is_empty() {
        body = body.push(message_text(
            "Documents you open or save will be listed here.",
        ));
    } else {
        body = body.push(container(scrollable(rows).width(Fill)).max_height(LIST_HEIGHT + 40));
    }
    if list.checking() {
        body = body.push(
            text("Checking the files…")
                .size(12)
                .color(theme::colors().muted),
        );
    }
    let mut actions = row![].spacing(8);
    if !list.items().is_empty() {
        let clear = if list.armed() {
            "Confirm clearing the list"
        } else {
            "Clear list"
        };
        actions = actions.push(buttons.secondary(clear, Control::Recent(RecentChoice::Clear)));
    }
    actions = actions
        .push(space::horizontal())
        .push(buttons.secondary("Close", Control::Cancel));
    card("Open recent", body.push(actions))
}

pub(super) fn location(path: &Path) -> Element<'_, Message> {
    text(storage::display(path))
        .size(12)
        .wrapping(text::Wrapping::Glyph)
        .color(theme::colors().muted)
        .into()
}

/// Files an unproven record would replace that are named; more are summed up.
const NAMED_FILES: usize = 6;

pub(super) fn unproven(files: &[PathBuf], buttons: Buttons) -> Element<'_, Message> {
    let mut named = column![].spacing(4);
    for path in files.iter().take(NAMED_FILES) {
        named = named.push(location(path));
    }
    if files.len() > NAMED_FILES {
        named = named.push(message_text("and more files"));
    }
    card(
        "Finish an interrupted save?",
        column![
            message_text(
                "A record of an interrupted save was found, and this editor cannot show that it wrote it. It may come from another profile, another computer or an older version. Nothing has been changed."
            ),
            message_text("If you replace, these files take the content the record staged:"),
            named,
            message_text(
                "Setting it aside changes no file and keeps the record, renamed. Deciding later asks again at the next start."
            ),
            row![
                buttons.secondary("Set aside", Control::Discard),
                space::horizontal(),
                buttons.secondary("Decide later", Control::Cancel),
                buttons.primary("Replace these files", Control::Confirm),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
}

pub(super) fn trust(question: &Asked, buttons: Buttons) -> Element<'_, Message> {
    let mut answers = row![].spacing(8);
    if question.has_other_way() {
        answers = answers.push(buttons.secondary("Only the engine", Control::Discard));
    }
    card(
        "Allow this project to run?",
        column![
            message_text(
                "Building into a project, running it and reading its scripts start the engine on it, and that can run any code the project holds. Allow it only if you know where the project comes from."
            ),
            location(&question.project),
            message_text("You are asked once. If the project moves, you are asked again."),
            answers
                .push(space::horizontal())
                .push(buttons.secondary("Cancel", Control::Cancel))
                .push(buttons.primary("Allow this project", Control::Confirm)),
        ]
        .spacing(12),
    )
}

pub(super) fn upgrade(path: &Path, buttons: Buttons) -> Element<'_, Message> {
    card(
        "Update the file format?",
        column![
            location(path),
            message_text(
                "This document now contains content that needs a newer file format, such as variables, functions or deleted graph identities. Earlier versions of Frameworks may not open it. A copy of the current file is kept next to it, named for its format, before it is replaced."
            ),
            row![
                space::horizontal(),
                buttons.secondary("Cancel", Control::Cancel),
                buttons.primary("Keep a copy and save", Control::Confirm),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
}

impl Studio {
    pub(super) fn revert<'a>(
        &'a self,
        question: &'a Question,
        buttons: Buttons,
    ) -> Element<'a, Message> {
        let mut body = column![
            text(self.document_name(question.key()))
                .size(14)
                .color(theme::colors().accent),
            location(question.path()),
        ]
        .spacing(12);
        if question.external() {
            body = body.push(
                text("Another program changed this file since you opened or last saved it. Reverting loads that newer content.")
                    .size(13)
                    .color(theme::colors().red),
            );
        }
        card(
            "Revert to saved?",
            body.push(message_text(
                "The open document is replaced by the file. Unsaved changes and the undo history of this document are discarded. The file itself is not modified.",
            ))
            .push(
                row![
                    space::horizontal(),
                    buttons.secondary("Cancel", Control::Cancel),
                    buttons.secondary("Revert", Control::Confirm),
                ]
                .spacing(8),
            ),
        )
    }
}

/// What connecting a Godot editor adds to the project.
pub(super) fn bridge(root: &Path, buttons: Buttons) -> Element<'static, Message> {
    card(
        "Connect the Godot editor",
        column![
            message_text(
                "Adds a small plugin, addons/frameworks_bridge, to your project. With it, an open Godot editor shows the scenes you ask for here and offers to restart after a build. Turn it on in Godot: Project > Project Settings > Plugins."
            ),
            text(storage::display(root))
                .size(12)
                .wrapping(text::Wrapping::Glyph)
                .color(theme::colors().muted),
            row![
                space::horizontal(),
                buttons.secondary("Cancel", Control::Cancel),
                buttons.primary("Add or update the plugin", Control::Confirm),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
}

impl Studio {
    pub(super) fn unverified(&self, key: u64, buttons: Buttons) -> Element<'_, Message> {
        let path = self
            .workspace
            .get(key)
            .and_then(|document| document.unverified())
            .map(|publication| storage::display(&publication.binding.path));
        let mut body = column![message_text(
            "Frameworks wrote this document but could not read the file back as written. Your work stays open and counts as unsaved until the file is confirmed."
        )]
        .spacing(12);
        if let Some(path) = path {
            body = body.push(
                text(path)
                    .size(12)
                    .wrapping(text::Wrapping::Glyph)
                    .color(theme::colors().muted),
            );
        }
        card(
            "Save not confirmed",
            body.push(
                row![
                    buttons.secondary("Save a copy…", Control::SaveCopy),
                    space::horizontal(),
                    buttons.secondary("Keep editing", Control::Cancel),
                    buttons.primary("Check again", Control::Confirm),
                ]
                .spacing(8),
            ),
        )
    }
}
