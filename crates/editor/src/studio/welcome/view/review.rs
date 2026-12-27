//! The review of an engine project: what it holds, what adopting it would write
//! and the decision. Everything it shows was prepared off this thread.

use super::new::{alert, listed};
use super::steps::{Sheet, place};
use super::{hub, muted, press, primary};
use crate::studio::trust::WARNING;
use crate::studio::view::frame;
use crate::studio::welcome::adopt::{Msg as Review, PAGE};
use crate::studio::welcome::{Candidate, Msg, Request};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{Column, checkbox, column, row, scrollable, text};
use iced::{Element, Fill, FillPortion};
use std::path::Path;

const TITLE: &str = "Review Project";
const MANDATORY: &str = "Frameworks will create the project manifest and the files listed above. Original scenes, scripts and project settings stay unchanged. Generated skeletons contain no migrated behavior and are not attached to scenes. Running native code requires resolving any migration blockers.";

fn review(message: Review) -> Message {
    hub(Msg::Review(message))
}

fn skeletons(on: bool) -> Message {
    review(Review::Skeletons(on))
}

fn report(on: bool) -> Message {
    review(Review::Report(on))
}

fn toggle<'a>(
    label: &'static str,
    on: bool,
    enabled: bool,
    message: fn(bool) -> Message,
) -> Element<'a, Message> {
    let shown = checkbox(on)
        .label(label)
        .on_toggle_maybe(enabled.then_some(message))
        .size(14)
        .text_size(13);
    crate::access::check("", on, enabled.then(|| message(!on)), shown)
}

fn way<'a>(
    label: &'a str,
    named: &'a str,
    offered: bool,
    chosen: bool,
    free: bool,
) -> Element<'a, Message> {
    let message = free.then(|| review(Review::Workspace(offered)));
    if offered == chosen {
        primary(label, message).name(named).into()
    } else {
        press(label, message).into()
    }
}

fn column_of<'a>(content: Column<'a, Message>, portion: u16) -> Element<'a, Message> {
    scrollable(content.spacing(14).padding([0, 8]).width(Fill))
        .width(FillPortion(portion))
        .height(Fill)
        .into()
}

impl Studio {
    pub(super) fn review_sheet(&self) -> Sheet<'_> {
        let root = self.hub.reviewing().map(Candidate::root);
        if self.hub.adoption().stopped().is_some() {
            return self.stopped_adoption(root);
        }
        if self.hub.adoption().held().is_none() {
            return self.unplanned(root);
        }
        let parts = row![
            column_of(column![self.outputs(), self.inventory()], 3),
            column_of(column![self.decisions()], 2),
        ]
        .spacing(12)
        .height(Fill);
        let (confirmation, answers) = self.confirmation();
        let body = column![self.summary(), parts, confirmation]
            .spacing(12)
            .height(Fill);
        let mut sheet = Sheet::new(TITLE, body);
        // What is being written is not left.
        sheet.close = (!self.hub.adoption().writing()).then(|| hub(Msg::Cancel));
        sheet.answers = answers;
        sheet.width = frame::WIDE;
        sheet.scrolls = false;
        sheet
    }

    /// Still being read, or why it could not be. Nothing can be adopted.
    fn unplanned<'a>(&'a self, root: Option<&Path>) -> Sheet<'a> {
        let body = column![].push(root.map(place)).spacing(10);
        match self.hub.adoption().failed() {
            Some(why) => {
                let retry = primary("Retry", Some(hub(Msg::Retry)));
                Sheet::new(TITLE, body.push(alert(why))).back(vec![retry.into()])
            }
            None => Sheet::new(TITLE, body.push(muted("Inspecting the project…"))).back(Vec::new()),
        }
    }

    fn stopped_adoption<'a>(&'a self, root: Option<&Path>) -> Sheet<'a> {
        let Some(stopped) = self.hub.adoption().stopped() else {
            return Sheet::new(TITLE, column![]).back(Vec::new());
        };
        let mut body = column![place(&stopped.path), alert(stopped.why.as_str())].spacing(10);
        if stopped.staging_left {
            body = body.push(alert(
                "A temporary file could not be removed from the folder.",
            ));
        }
        body = body
            .push(listed("Created", &stopped.published))
            .push(listed("Missing", &stopped.missing))
            .push(text("What was created is kept. Nothing was replaced or deleted.").size(13));
        let mut answers = Vec::new();
        let upgrade = root.filter(|_| stopped.upgrade);
        if let Some(root) = upgrade {
            let ask = hub(Msg::Ask(Request::OpenFolder(root.to_path_buf())));
            answers.push(primary("Upgrade Project", Some(ask)).into());
        }
        let again = Some(hub(Msg::Retry));
        let again = if upgrade.is_some() {
            press("Inspect Again", again)
        } else {
            primary("Inspect Again", again)
        };
        answers.push(again.into());
        Sheet::new(stopped.title, body).back(answers)
    }

    fn summary(&self) -> Column<'_, Message> {
        let Some(held) = self.hub.adoption().held() else {
            return Column::new();
        };
        let mut body = column![place(held.plan.root())].spacing(4);
        for line in held.plan.header() {
            body = body.push(text(line).size(13));
        }
        for warning in held.plan.warnings() {
            body = body.push(text(warning).size(12).color(theme::colors().warning));
        }
        body
    }

    fn decisions(&self) -> Column<'_, Message> {
        let adoption = self.hub.adoption();
        let Some(held) = adoption.held() else {
            return Column::new();
        };
        let (plan, options) = (&held.plan, held.options);
        let free = !adoption.writing();
        let ways = uniform([
            way(
                "Create visual workspace",
                "Create visual workspace, selected",
                true,
                options.workspace,
                free,
            ),
            way(
                "Register without visual documents",
                "Register without visual documents, selected",
                false,
                options.workspace,
                free,
            ),
        ])
        .fill()
        .spacing(8.0);
        let candidates = !plan.classes().is_empty();
        let mut body = column![frame::category("Decisions"), ways].spacing(8);
        if !plan.catalog() {
            let prepare = free.then(|| hub(Msg::PrepareCatalog));
            let prepare = press("Prepare Catalog from Home", prepare);
            body = body.push(uniform([prepare]).fill());
        }
        if options.workspace
            && let Some(why) = plan.graphs()
        {
            body = body.push(alert(why));
        }
        body = body.push(toggle(
            "Generate class skeletons",
            options.workspace && options.skeletons,
            free && options.workspace && candidates,
            skeletons,
        ));
        if !candidates {
            body = body.push(muted(if plan.catalog() {
                "No class can be verified. Each script use is listed with its reason."
            } else {
                "Class skeletons need a compatible catalog."
            }));
        }
        if let Some(why) = plan
            .refused()
            .filter(|_| options.workspace && options.skeletons)
        {
            let told = [
                "Class skeletons cannot be generated: ",
                why,
                ". Turn them off to adopt.",
            ];
            body = body.push(alert(told.concat()));
        }
        body = body.push(toggle(
            "Write FRAMEWORKS_MIGRATION.md",
            options.report,
            free && !plan.report_present(),
            report,
        ));
        if plan.report_present() {
            body = body.push(alert(
                "FRAMEWORKS_MIGRATION.md is there already and is not touched. The project is adopted without a report.",
            ));
        }
        body.push(muted(if plan.blocked() {
            "Execution: native code does not run until the migration blockers are resolved."
        } else {
            "Execution: no migration blockers were found."
        }))
    }

    fn outputs(&self) -> Column<'_, Message> {
        let Some(held) = self.hub.adoption().held() else {
            return Column::new();
        };
        let mut body = column![frame::category("Files to be created")].spacing(3);
        for path in held.plan.outputs(held.options) {
            body = body.push(muted(path));
        }
        body
    }

    /// One page of the inventory, with the way to the others.
    pub(in crate::studio) fn inventory(&self) -> Column<'_, Message> {
        let Some(held) = self.hub.adoption().held() else {
            return Column::new();
        };
        let rows = held.plan.rows();
        let first = held.page.saturating_mul(PAGE);
        let shown = rows.iter().skip(first).take(PAGE);
        let last = first.saturating_add(shown.len());
        let from = first.saturating_add(1).min(rows.len());
        let counted = [
            "Inventory · ",
            &from.to_string(),
            "–",
            &last.to_string(),
            " of ",
            &rows.len().to_string(),
        ]
        .concat();
        let previous = held
            .page
            .checked_sub(1)
            .map(|page| review(Review::Page(page)));
        let next = held.page.saturating_add(1);
        let next = (next < held.pages()).then(|| review(Review::Page(next)));
        let pages = uniform([press("Previous", previous), press("Next", next)]).spacing(8.0);
        let mut body = column![text(counted).size(13).font(theme::strong()), pages].spacing(8);
        for found in shown {
            let title = text(&found.title)
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph);
            let status = found.status(held.options).map(|status| {
                text(status)
                    .size(12)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .color(theme::colors().accent)
            });
            let entry = column![
                title,
                muted(found.caption()).wrapping(text::Wrapping::WordOrGlyph)
            ]
            .push(status)
            .spacing(2);
            body = body.push(entry);
        }
        body
    }

    /// The mandatory text, always in view, and the answers.
    fn confirmation(&self) -> (Column<'_, Message>, Vec<Element<'_, Message>>) {
        let adoption = self.hub.adoption();
        let (Some(held), Some(candidate)) = (adoption.held(), self.hub.reviewing()) else {
            let back = press("Back", Some(hub(Msg::Cancel)));
            return (column![], vec![back.into()]);
        };
        let free = !adoption.writing();
        let ready = free && held.plan.unfit(held.options).is_none();
        let mut body = column![text(MANDATORY).size(12)].spacing(8);
        if let Some(why) = adoption.note() {
            body = body.push(alert(why));
        }
        if !free {
            body = body.push(muted("Writing the project files…"));
        }
        let mut answers = Vec::new();
        if self.allowed(candidate) {
            let confirm = ready.then(|| review(Review::Confirm));
            answers.push(primary("Adopt Project", confirm).into());
        } else {
            body = body.push(text(WARNING).size(12));
            let safe = ready.then(|| hub(Msg::OpenSafe));
            let trusted = ready.then(|| hub(Msg::TrustAndOpen));
            answers.push(primary("Adopt and Open in Safe Mode", safe).into());
            answers.push(press("Adopt, Trust and Open", trusted).into());
        }
        answers.push(press("Cancel", free.then(|| hub(Msg::Cancel))).into());
        (body, answers)
    }
}
