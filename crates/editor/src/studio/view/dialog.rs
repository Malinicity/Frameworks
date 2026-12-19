//! Modal surfaces for file decisions, drawn inside the editor window.

mod authoring;
mod documents;
mod graphs;
mod merge;
mod settings;

use super::{action, line};
use crate::access::button;
use crate::storage::{self, Expect, draft};
use crate::studio::files::{
    Action, After, Browser, Choice, Control, Dialog, NAME_ID, Purpose, Recovery,
};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{
    Column, center, column, container, opaque, row, scrollable, space, text, text_input,
};
use iced::{Element, Fill, Theme};

const WIDTH: u32 = 540;
const LIST_HEIGHT: u32 = 260;

fn file(action: Action) -> Message {
    Message::File(action)
}

fn primary(label: &str, message: Option<Message>) -> Element<'_, Message> {
    button(text(label).size(13))
        .padding([6, 14])
        .style(theme::selected)
        .on_press_maybe(message)
        .into()
}

fn secondary(label: &str, message: Option<Message>) -> Element<'_, Message> {
    action(label, message).padding([6, 14]).into()
}

/// Draws the buttons of one decision, ringing the one the keyboard reached.
#[derive(Clone, Copy)]
struct Buttons(Option<Control>);

impl Buttons {
    fn draw(
        self,
        label: &str,
        control: Control,
        style: fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style,
    ) -> Element<'_, Message> {
        let ringed = self.0 == Some(control);
        button(text(label).size(13))
            .padding([6, 14])
            .style(move |theme, status| {
                let style = style(theme, status);
                if ringed { theme::ringed(style) } else { style }
            })
            .on_press(file(control.action()))
            .into()
    }

    fn primary(self, label: &str, control: Control) -> Element<'_, Message> {
        self.draw(label, control, theme::selected)
    }

    fn secondary(self, label: &str, control: Control) -> Element<'_, Message> {
        self.draw(label, control, theme::control)
    }
}

fn card<'a>(title: &'a str, body: Column<'a, Message>) -> Element<'a, Message> {
    let content = column![text(title).size(15), line(), body].spacing(12);
    crate::access::dialog(
        title,
        opaque(
            center(
                container(content)
                    .padding(16)
                    .max_width(WIDTH)
                    .style(theme::popup),
            )
            .padding(12)
            .style(theme::scrim),
        ),
    )
}

fn message_text(content: &str) -> Element<'_, Message> {
    text(content).size(13).color(theme::colors().text).into()
}

impl Studio {
    pub(super) fn dialog(&self) -> Option<Element<'_, Message>> {
        let dialog = self.files.dialog.as_ref()?;
        let buttons = Buttons(self.files.focused());
        Some(match dialog {
            Dialog::Browse(browser) => browse(browser),
            Dialog::Unsaved { key, after } => self.unsaved(*key, *after, buttons),
            Dialog::Conflict { key, .. } => self.conflict(*key, buttons),
            Dialog::Confirm {
                path,
                expect,
                outside,
                ..
            } => confirm(
                path,
                matches!(expect, Expect::Matches(_)),
                *outside,
                buttons,
            ),
            Dialog::Recovery(recovery) => recover(recovery, buttons),
            Dialog::Upgrade { path, .. } => documents::upgrade(path, buttons),
            Dialog::Unproven { files, .. } => documents::unproven(files, buttons),
            Dialog::Unverified { key } => self.unverified(*key, buttons),
            Dialog::Recent(list) => documents::recent(list, buttons),
            Dialog::Revert(question) => self.revert(question, buttons),
            Dialog::Merge(review) => merge::review(review, buttons),
            Dialog::Connect(list) => graphs::connections(list, buttons),
            Dialog::GraphName(form) => graphs::name_form(form),
            Dialog::Settings(form) => settings::preferences(form, &self.authoring),
            Dialog::DeleteGraph { tab } => self.deletion(*tab, buttons),
            Dialog::Impact { plan, .. } => graphs::impact(plan.impact(), buttons),
            Dialog::Notice {
                title,
                message,
                path,
            } => card(
                title,
                column![
                    message_text(message),
                    text(path)
                        .size(12)
                        .wrapping(text::Wrapping::Glyph)
                        .color(theme::colors().muted),
                    row![
                        space::horizontal(),
                        buttons.primary("Close", Control::Cancel)
                    ],
                ]
                .spacing(12),
            ),
        })
    }

    fn document_name(&self, key: u64) -> &str {
        match self.workspace.get(key) {
            Some(document) => document.name(),
            None => "",
        }
    }

    fn unsaved(&self, key: u64, after: After, buttons: Buttons) -> Element<'_, Message> {
        let discard = if after == After::Exit {
            "Discard and continue"
        } else {
            "Discard changes"
        };
        card(
            "Save changes?",
            column![
                text(self.document_name(key)).size(14).color(theme::colors().accent),
                message_text(
                    "This document has changes that are not saved. Discarding them cannot be undone."
                ),
                row![
                    buttons.secondary(discard, Control::Discard),
                    space::horizontal(),
                    buttons.secondary("Cancel", Control::Cancel),
                    buttons.primary("Save", Control::Confirm),
                ]
                .spacing(8),
            ]
            .spacing(12),
        )
    }

    fn conflict(&self, key: u64, buttons: Buttons) -> Element<'_, Message> {
        card(
            "The file changed on disk",
            column![
                text(self.document_name(key)).size(14).color(theme::colors().accent),
                message_text(
                    "Another program changed or removed this file since it was opened or last saved. Cancel keeps both the file and your changes as they are."
                ),
                row![
                    buttons.secondary("Overwrite", Control::Confirm),
                    space::horizontal(),
                    buttons.secondary("Cancel", Control::Cancel),
                    buttons.primary("Save As…", Control::SaveCopy),
                ]
                .spacing(8),
            ]
            .spacing(12),
        )
    }
}

fn confirm(
    path: &std::path::Path,
    replace: bool,
    outside: bool,
    buttons: Buttons,
) -> Element<'_, Message> {
    let mut body = column![
        text(storage::display(path))
            .size(12)
            .wrapping(text::Wrapping::Glyph)
            .color(theme::colors().muted)
    ]
    .spacing(12);
    if replace {
        body = body.push(message_text(
            "A file with this name already exists. Saving here replaces its content.",
        ));
    }
    if outside {
        body = body.push(message_text(
            "This location is outside the folder Frameworks was started in.",
        ));
    }
    let accept = if replace { "Replace" } else { "Save here" };
    card(
        "Confirm location",
        body.push(
            row![
                space::horizontal(),
                buttons.secondary("Cancel", Control::Cancel),
                buttons.primary(accept, Control::Confirm),
            ]
            .spacing(8),
        ),
    )
}

fn browse(browser: &Browser) -> Element<'_, Message> {
    let (title, accept) = match browser.purpose() {
        Purpose::Open => ("Open document", "Open"),
        Purpose::Save { .. } => ("Save document as", "Save"),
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
    let up = button(text("›  ..").size(12))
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
            "File name",
            text_input("File name", browser.name())
                .id(NAME_ID)
                .size(13)
                .padding(8)
                .on_input(|value| file(Action::Name(value)))
                .on_submit(file(Action::Submit))
        ),
    ]
    .spacing(10);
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
    }
    if browser.busy() {
        body = body.push(text("Reading…").size(12).color(theme::colors().muted));
    }
    card(
        title,
        body.push(
            row![
                space::horizontal(),
                secondary("Cancel", Some(file(Action::Cancel))),
                primary(accept, idle.then(|| file(Action::Submit))),
            ]
            .spacing(8),
        ),
    )
}

fn draft_row(
    index: usize,
    found: &draft::Found,
    armed: bool,
    keys: Buttons,
) -> Element<'_, Message> {
    let discard = if armed { "Confirm discard" } else { "Discard" };
    let mut content = column![].spacing(7);
    match &found.draft {
        Ok(saved) => {
            let nodes: usize = saved
                .document
                .graphs
                .iter()
                .map(|graph| graph.data.nodes.len())
                .sum();
            content = match &saved.origin {
                Some(origin) => content.push(
                    text(storage::display(&origin.path))
                        .size(12)
                        .wrapping(text::Wrapping::Glyph),
                ),
                None => content.push(text("Document that was never saved").size(12)),
            };
            let mut summary = row![
                text(saved.document.graphs.len()).size(11),
                text("graphs ·").size(11).color(theme::colors().muted),
                text(nodes).size(11),
                text("nodes").size(11).color(theme::colors().muted),
            ]
            .spacing(5);
            if let Some(graph) = saved.document.graphs.first() {
                summary = summary.push(text(&*graph.name).size(11).color(theme::colors().muted));
            }
            content = content.push(summary);
            let mut buttons =
                row![keys.primary("Recover", Control::Recovery(Choice::Recover(index)))].spacing(8);
            if saved.origin.is_some() {
                buttons = buttons
                    .push(keys.secondary("Keep both", Control::Recovery(Choice::KeepBoth(index))));
            }
            content = content.push(
                buttons.push(keys.secondary(discard, Control::Recovery(Choice::Discard(index)))),
            );
        }
        Err(error) => {
            content = content
                .push(text(error.message()).size(12).color(theme::colors().red))
                .push(
                    text(storage::display(&found.file))
                        .size(11)
                        .color(theme::colors().muted),
                )
                .push(keys.secondary(discard, Control::Recovery(Choice::Discard(index))));
        }
    }
    container(content)
        .padding(10)
        .width(Fill)
        .style(|_| theme::surface(theme::colors().dock))
        .into()
}

fn recover(recovery: &Recovery, buttons: Buttons) -> Element<'_, Message> {
    let mut rows = column![].spacing(6);
    for (index, found) in recovery.found().iter().enumerate() {
        rows = rows.push(draft_row(
            index,
            found,
            recovery.armed() == Some(index),
            buttons,
        ));
    }
    if recovery.more() > 0 {
        let note = row![
            text(recovery.more()).size(11),
            text("more drafts will be listed after these are handled.")
                .size(11)
                .color(theme::colors().muted),
        ];
        rows = rows.push(note.spacing(5));
    }
    card(
        "Recover unsaved work",
        column![
            message_text(
                "Frameworks closed while these documents had unsaved changes. Nothing is replaced until you save."
            ),
            container(scrollable(rows).width(Fill)).max_height(LIST_HEIGHT + 40),
            row![
                space::horizontal(),
                buttons.secondary("Decide later", Control::Cancel)
            ],
        ]
        .spacing(12),
    )
}
