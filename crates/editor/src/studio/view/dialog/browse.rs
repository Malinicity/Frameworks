//! The integrated file chooser.

use super::{LIST_HEIGHT, NARROW, answers, card, closes, file, primary, secondary};
use crate::access::button;
use crate::studio::Message;
use crate::studio::files::{Action, Browser, NAME_ID, Purpose};
use crate::theme;
use iced::widget::{column, container, row, scrollable, text, text_input};
use iced::{Element, Fill};

const FOLDER_NAME: &str = "Folder inside, or empty for this one";

pub(super) fn browse(browser: &Browser) -> Element<'_, Message> {
    let (title, accept, label) = match browser.purpose() {
        Purpose::Open => ("Open document", "Open", "File name"),
        Purpose::Compare { .. } => ("Compare with a file", "Compare", "File name"),
        Purpose::Manifest => ("Open project", "Open", "Project file"),
        Purpose::Folder => ("Open folder", "Open folder", FOLDER_NAME),
        Purpose::Import => ("Import Godot project", "Import", FOLDER_NAME),
        Purpose::ImportFile => ("Import file", "Choose", "File name"),
        Purpose::Parent => ("Location of the new project", "Use folder", FOLDER_NAME),
        Purpose::Locate => ("Locate project", "Open", "Project file"),
        Purpose::Rows { .. } => ("Import rows", "Read", "File name"),
        Purpose::Save { .. } => ("Save document as", "Save", "File name"),
        Purpose::SaveTemplate => ("Save selection as template", "Save", "Template name"),
        Purpose::InsertTemplate => ("Insert template", "Insert", "Template file"),
        Purpose::Content { .. } => ("Write game content as Rust", "Write", "File name"),
        Purpose::Profile => ("Export the profile as CSV", "Export", "File name"),
        Purpose::Copy { .. } => ("Export a copy of the document", "Export", "File name"),
        Purpose::Source { .. } => ("Export the Rust source", "Export", FOLDER_NAME),
        Purpose::Report => ("Write an issue report draft", "Write", "File name"),
    };
    let idle = !browser.busy();
    let choose = |entry: &crate::studio::files::Entry, label: &str| {
        let mut content = row![].spacing(8);
        content = content.push(
            text(if entry.folder { "›" } else { "◇" })
                .size(12)
                .width(12)
                .color(theme::colors().accent),
        );
        button(content.push(text(label.to_owned()).size(12)))
            .width(Fill)
            .padding([5, 8])
            .style(if !entry.folder && entry.name == browser.name() {
                theme::selected
            } else {
                theme::flat
            })
            .on_press_maybe(idle.then(|| file(Action::Choose(entry.clone()))))
    };
    // Its mark and its words stand in the columns of the entries under it.
    let up = row![text("›").size(12).width(12), text("..").size(12)].spacing(8);
    let up = button(up)
        .name("›  ..")
        .width(Fill)
        .padding([5, 8])
        .style(theme::flat)
        .on_press_maybe(idle.then(|| {
            file(Action::Choose(crate::studio::files::Entry {
                folder: true,
                name: String::from(".."),
            }))
        }));
    let mut rows = column![up].spacing(1);
    for entry in browser.entries() {
        rows = rows.push(choose(entry, &entry.name));
    }
    let mut body = column![
        row![
            crate::access::field(
                "Folder",
                text_input("Folder", browser.location())
                    .size(12)
                    .padding(7)
                    .on_input(|value| file(Action::Location(value)))
                    .on_submit(file(Action::Go))
            ),
            secondary("Go", idle.then(|| file(Action::Go))),
        ]
        .spacing(8),
        container(scrollable(rows).height(Fill).width(Fill))
            .height(LIST_HEIGHT)
            .padding(4)
            .style(|_| theme::surface(theme::colors().dock)),
        crate::access::field(
            label,
            text_input(label, browser.name())
                .id(NAME_ID)
                .size(13)
                .padding(8)
                .on_input(|value| file(Action::Name(value)))
                .on_submit(file(Action::Submit))
        ),
    ]
    .spacing(10);
    if browser.first_graph() {
        let told = "This project names no startup document. A graph saved inside it is then proposed as one.";
        body = body.push(text(told).size(12).color(theme::colors().accent));
    }
    if browser.purpose() == (Purpose::Source { stale: true }) {
        let told = "The generated source is older than the document. Compile first to export what the document says now.";
        body = body.push(text(told).size(12).color(theme::colors().accent));
    }
    let (more, unreadable) = browser.omitted();
    if more > 0 {
        let note = row![
            text(more).size(11),
            text("more entries are not listed. Type a file name to open one of them.")
                .size(11)
                .color(theme::colors().muted),
        ];
        body = body.push(note.spacing(5).wrap());
    }
    if unreadable > 0 {
        let note = row![
            text(unreadable).size(11),
            text("entries in this folder could not be read.")
                .size(11)
                .color(theme::colors().muted),
        ];
        body = body.push(note.spacing(5).wrap());
    }
    if let Some((error, at)) = browser.error() {
        let mut notice = row![text(error).size(12).color(theme::colors().red)].spacing(6);
        if let Some(number) = at {
            notice = notice.push(text("Line").size(12).color(theme::colors().red));
            notice = notice.push(text(number).size(12).color(theme::colors().red));
        }
        body = body.push(notice.wrap());
        if let Some(told) = browser.told() {
            body = body.push(text(told).size(12).color(theme::colors().red));
        }
    }
    if browser.busy() {
        body = body.push(text("Reading…").size(12).color(theme::colors().muted));
    }
    let bar = answers([
        primary(accept, idle.then(|| file(Action::Submit))),
        secondary("Cancel", closes()),
    ]);
    card(title, closes(), body, bar, NARROW)
}
