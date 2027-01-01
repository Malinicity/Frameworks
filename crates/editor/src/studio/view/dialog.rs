//! Modal surfaces for file decisions, drawn inside the editor window.

mod about;
mod assets;
mod authoring;
mod browse;
mod build_settings;
mod commands;
mod diff;
mod documents;
mod export;
mod formula;
mod graphs;
mod import_file;
mod import_options;
mod merge;
mod migrate;
mod project;
mod resource_tools;
mod rows;
mod settings;
mod shortcuts;
mod spread;

pub(in crate::studio) use authoring::section as environment;
pub(in crate::studio) use resource_tools::proposed;
pub(in crate::studio) use settings::reopen;

use super::action;
use super::frame::{self, Bar, NARROW, WIDE, category, field};
use crate::access::button;
use crate::storage::{self, Expect, draft};
use crate::studio::files::{Action, After, Choice, Control, Dialog, Recovery};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Fill, Theme};

const LIST_HEIGHT: u32 = 260;
/// What each button of a draft takes, the same in every row.
const DRAFT_BUTTON: f32 = 132.0;

fn file(action: Action) -> Message {
    Message::File(action)
}

fn primary(label: &str, message: Option<Message>) -> Element<'_, Message> {
    button(text(label).size(13).center())
        .padding([6, 14])
        .style(theme::primary)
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
        button(text(label).size(13).center())
            .padding([6, 14])
            .style(move |theme, status| {
                let style = style(theme, status);
                if ringed { theme::ringed(style) } else { style }
            })
            .on_press(file(control.action()))
            .into()
    }

    fn primary(self, label: &str, control: Control) -> Element<'_, Message> {
        self.draw(label, control, theme::primary)
    }

    fn secondary(self, label: &str, control: Control) -> Element<'_, Message> {
        self.draw(label, control, theme::control)
    }
}

/// What the close button of a title bar sends: what Cancel and Close send.
fn closes() -> Option<Message> {
    Some(file(Action::Cancel))
}

/// A bar with nothing on its left.
fn answers<'a, const N: usize>(answers: [Element<'a, Message>; N]) -> Bar<'a> {
    Bar {
        left: Vec::new(),
        answers: Vec::from(answers),
    }
}

/// A bar with what discards or removes apart from the answers.
fn split<'a, const N: usize>(
    left: Element<'a, Message>,
    answers: [Element<'a, Message>; N],
) -> Bar<'a> {
    Bar {
        left: Vec::from([left]),
        answers: Vec::from(answers),
    }
}

fn card<'a>(
    title: &'a str,
    close: Option<Message>,
    body: impl Into<Element<'a, Message>>,
    bar: Bar<'a>,
    width: u32,
) -> Element<'a, Message> {
    frame::modal(title, frame::window(title, close, body, bar, width))
}

fn message_text(content: &str) -> Element<'_, Message> {
    text(content).size(13).color(theme::colors().text).into()
}

impl Studio {
    pub(super) fn dialog(&self) -> Option<Element<'_, Message>> {
        let dialog = self.files.dialog.as_ref()?;
        let buttons = Buttons(self.files.focused());
        Some(match dialog {
            Dialog::Browse(browser) => browse::browse(browser),
            Dialog::Commands(query) => commands::palette(self, query),
            Dialog::Shortcuts(form) => shortcuts::editor(form),
            Dialog::Formula { text, error } => formula::formula(text, *error),
            Dialog::Diff(held) => diff::sides(held, self.workspace.active, buttons),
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
                outside.then(|| self.project_folder().is_some()),
                buttons,
            ),
            Dialog::About => about::about(buttons),
            Dialog::Startup(order) => documents::startup(order, buttons),
            Dialog::Recovery(recovery) => recover(recovery, buttons),
            Dialog::Upgrade { path, .. } => documents::upgrade(path, buttons),
            Dialog::Unproven { files, .. } => documents::unproven(files, buttons),
            Dialog::Export(form) => export::export(form),
            Dialog::BuildSettings => build_settings::build_settings(self),
            Dialog::Replace(delivery) => documents::replace(delivery, buttons),
            Dialog::Assets(form) => assets::assets(form),
            Dialog::ImportOptions(form) => import_options::options(form, buttons),
            Dialog::ImportFile(form) => import_file::import(form, buttons),
            Dialog::ResourceTools(form) => {
                let blocked = self.tools_blocked(form);
                let catalog = self.reference.held().map(|held| &held.catalog);
                resource_tools::resource_tools(form, &self.resources, blocked, catalog)
            }
            Dialog::Spread(made) => spread::documents(made, buttons),
            Dialog::Migrate(made) => migrate::changes(made, buttons),
            Dialog::Unverified { key } => self.unverified(*key, buttons),
            Dialog::Recent(list) => documents::recent(list, buttons),
            Dialog::Revert(question) => self.revert(question, buttons),
            Dialog::Merge(review) => merge::review(review, buttons),
            Dialog::Connect(list) => graphs::connections(list, buttons),
            Dialog::GraphName(form) => graphs::name_form(form),
            Dialog::Settings(form) => settings::preferences(self, form),
            Dialog::Project(form) => project::project(form),
            Dialog::DeleteGraph { tab } => self.deletion(*tab, buttons),
            Dialog::Impact { key, plan } => {
                let document = self.workspace.get(*key);
                let symbols = document.map(|held| held.authoring().symbols());
                graphs::impact((plan, symbols), buttons)
            }
            Dialog::Rows(held) => rows::sheet(held, buttons),
            // Leaving would discard the report, so the title bar offers no way out.
            Dialog::Report(pending) => card(
                "Project adopted. Migration report was not written.",
                None,
                column![
                    text(pending.why()).size(12).color(theme::colors().red),
                    message_text(
                        "Retry Report writes only the report. Continuing without it discards it."
                    ),
                ]
                .spacing(12),
                split(
                    buttons.secondary("Continue Without Report", Control::Cancel),
                    [buttons.primary("Retry Report", Control::Confirm)],
                ),
                NARROW,
            ),
            Dialog::Notice {
                title,
                message,
                path,
            } => card(
                title,
                closes(),
                column![
                    message_text(message),
                    container(scrollable(
                        text(path)
                            .size(12)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .color(theme::colors().muted)
                            .width(iced::Fill),
                    ))
                    .max_height(420),
                ]
                .spacing(12),
                answers([buttons.primary("Close", Control::Cancel)]),
                NARROW,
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
        let discard = if matches!(after, After::Exit | After::Project) {
            "Discard and continue"
        } else {
            "Discard changes"
        };
        card(
            "Save changes?",
            closes(),
            column![
                text(self.document_name(key)).size(14).color(theme::colors().accent),
                message_text(
                    "This document has changes that are not saved. Discarding them cannot be undone."
                ),
            ]
            .spacing(12),
            split(
                buttons.secondary(discard, Control::Discard),
                [
                    buttons.primary("Save", Control::Confirm),
                    buttons.secondary("Cancel", Control::Cancel),
                ],
            ),
            NARROW,
        )
    }

    fn conflict(&self, key: u64, buttons: Buttons) -> Element<'_, Message> {
        card(
            "The file changed on disk",
            closes(),
            column![
                text(self.document_name(key)).size(14).color(theme::colors().accent),
                message_text(
                    "Another program changed or removed this file since it was opened or last saved. Cancel keeps both the file and your changes as they are."
                ),
            ]
            .spacing(12),
            split(
                buttons.secondary("Overwrite", Control::Confirm),
                [
                    buttons.primary("Save As…", Control::SaveCopy),
                    buttons.secondary("Cancel", Control::Cancel),
                ],
            ),
            NARROW,
        )
    }
}

fn confirm(
    path: &std::path::Path,
    replace: bool,
    outside: Option<bool>,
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
    if let Some(project) = outside {
        body = body.push(message_text(if project {
            "This location is outside the folder of the project."
        } else {
            "This location is outside the folder Frameworks was started in."
        }));
    }
    let accept = if replace { "Replace" } else { "Save here" };
    card(
        "Confirm location",
        closes(),
        body,
        answers([
            buttons.primary(accept, Control::Confirm),
            buttons.secondary("Cancel", Control::Cancel),
        ]),
        NARROW,
    )
}

fn draft_buttons(buttons: Vec<Element<'_, Message>>) -> Element<'_, Message> {
    let count = buttons.len() as f32;
    let width = DRAFT_BUTTON * count + 8.0 * (count - 1.0).max(0.0);
    container(uniform(buttons).spacing(8.0).fill())
        .width(width)
        .into()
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
                vec![keys.primary("Recover", Control::Recovery(Choice::Recover(index)))];
            if saved.origin.is_some() {
                buttons
                    .push(keys.secondary("Keep both", Control::Recovery(Choice::KeepBoth(index))));
            }
            buttons.push(keys.secondary(discard, Control::Recovery(Choice::Discard(index))));
            content = content.push(draft_buttons(buttons));
        }
        Err(error) => {
            content = content
                .push(text(error.message()).size(12).color(theme::colors().red))
                .push(
                    text(storage::display(&found.file))
                        .size(11)
                        .color(theme::colors().muted),
                )
                .push(draft_buttons(vec![keys.secondary(
                    discard,
                    Control::Recovery(Choice::Discard(index)),
                )]));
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
        closes(),
        column![
            message_text(
                "Frameworks closed while these documents had unsaved changes. Nothing is replaced until you save."
            ),
            container(scrollable(rows).width(Fill)).max_height(LIST_HEIGHT + 40),
        ]
        .spacing(12),
        answers([buttons.secondary("Decide later", Control::Cancel)]),
        WIDE,
    )
}
