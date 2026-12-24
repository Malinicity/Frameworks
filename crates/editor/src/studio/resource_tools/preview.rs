//! Asking what a tool would change and say, and taking the answer only while it is still what
//! would be asked now.

use super::{Msg, STALE, Stage, Ticket};
use crate::studio::build::spawn;
use crate::studio::trust::{self, Warrant};
use crate::studio::{Message, Studio};
use builder::{Proposal, Request, ToolError, preview};
use iced::Task;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const NOTHING: &str = "The tool found nothing to change";
const SAID: &str = "The tool changes nothing · its report is above";

/// What the worker of a preview runs: the tool of the project, only while its
/// grant still holds.
pub(super) fn granted_preview(
    warrant: Option<&Warrant>,
    request: &Request<'_>,
    cancel: &AtomicBool,
) -> Result<Proposal, ToolError> {
    trust::check(warrant).map_err(ToolError::Failed)?;
    preview(request, cancel)
}

impl super::Form {
    /// Anything that was proposed was for what was chosen before.
    pub(super) fn changed(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.revision = self.revision.wrapping_add(1);
        self.stage = Stage::Idle;
        self.note = None;
    }
}

impl Studio {
    pub(super) fn preview_tool(&mut self) -> Task<Message> {
        let Some(project) = self.resource_project() else {
            return Task::none();
        };
        let blocked = match &self.files.dialog {
            Some(crate::studio::files::Dialog::ResourceTools(form)) => self.tools_blocked(form),
            _ => return Task::none(),
        };
        let (state, engine) = (
            self.state_folder(),
            crate::studio::run::project::engine(self.prefs.engine.as_deref()),
        );
        let generation = self.admitted_kit().cloned();
        let (loads, cores) = match &self.build.product {
            Some(held) => (held.tools.loads(), held.tools.cores()),
            None => (Vec::new(), false),
        };
        let operation = self.operation();
        let warrant = self.warrant();
        let epoch = self.build.epoch;
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        let (Some(at), None, Some(state), Ok(engine), Some(generation)) =
            (form.tool, blocked, state, engine, generation)
        else {
            form.note =
                Some(blocked.map_or_else(|| String::from("Choose a tool first"), str::to_owned));
            return Task::none();
        };
        let Some(tool) = form.tools.get(at).cloned() else {
            return Task::none();
        };
        let arguments = match form.arguments() {
            Ok(arguments) => arguments,
            Err(why) => {
                form.note = Some(why);
                return Task::none();
            }
        };
        let (scene, chosen) = (form.scene_path().map(str::to_owned), form.chosen());
        form.changed();
        form.stage = Stage::Running(operation);
        let ticket = Ticket {
            operation,
            open: form.open,
            revision: form.revision,
            generation: generation.number(),
            epoch,
            project: project.clone(),
        };
        let cancel = Arc::clone(&form.cancel);
        self.resources.report.clear();
        spawn(
            move || {
                let request = Request {
                    root: &state,
                    engine: Some(&engine),
                    project: &project,
                    generation: &generation,
                    loads: &loads,
                    cores,
                    class: &tool.class,
                    function: &tool.function,
                    arguments: &arguments,
                    scene: scene.as_deref().map(|scene| (scene, chosen.as_slice())),
                };
                granted_preview(warrant.as_ref(), &request, &cancel)
            },
            move |answer| {
                let made = match answer {
                    Ok(Ok(proposal)) => Ok(Arc::new(proposal)),
                    Ok(Err(ToolError::Cancelled)) | Err(_) => Err(String::new()),
                    Ok(Err(ToolError::Failed(why))) => Err(why),
                };
                Message::ResourceTools(Msg::Previewed(ticket, made))
            },
        )
    }

    /// Whether what `ticket` was asked for is still what would be asked now.
    pub(super) fn still_admitted(&self, ticket: &Ticket) -> bool {
        let kit = self.admitted_kit().map(builder::Generation::number);
        self.resource_project().as_ref() == Some(&ticket.project)
            && self.stranger().is_none()
            && self.build.epoch == ticket.epoch
            && kit == Some(ticket.generation)
    }

    pub(super) fn previewed(&mut self, ticket: Ticket, proposed: Result<Arc<Proposal>, String>) {
        let admitted = self.still_admitted(&ticket);
        let form = self.resource_form().filter(|form| {
            (form.open, form.revision) == (ticket.open, ticket.revision)
                && matches!(form.stage, Stage::Running(held) if held == ticket.operation)
        });
        let Some(form) = form else {
            return;
        };
        form.stage = Stage::Idle;
        match proposed {
            Ok(proposal) if admitted => {
                let nothing = if proposal.reports.is_empty() {
                    NOTHING
                } else {
                    SAID
                };
                form.note = proposal.is_empty().then(|| nothing.to_owned());
                let report = proposal.reports.clone();
                form.stage = Stage::Proposed(proposal, ticket);
                self.resources.report = report;
            }
            Ok(_) => form.note = Some(STALE.to_owned()),
            // A tool that was stopped says nothing.
            Err(why) => form.note = Some(why).filter(|why| !why.is_empty()),
        }
    }
}
