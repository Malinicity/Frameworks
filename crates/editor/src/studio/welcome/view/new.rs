//! The form of a new project and what its publication came to. Everything it
//! shows was checked before it is drawn.

use super::steps::{leave, page, place};
use super::{hub, muted, press, primary};
use crate::studio::welcome::create::{Attempt, Msg as Form};
use crate::studio::welcome::publish::Report;
use crate::studio::welcome::templates::{OUTPUTS, Problem, ProjectTemplate};
use crate::studio::welcome::{Msg, Request};
use crate::studio::{Message, Studio, reference};
use crate::theme;
use iced::widget::{Column, column, row, text, text_input};
use iced::{Element, Fill};
use std::path::Path;

const NAME_ID: &str = "frameworks-new-name";

fn form(message: Form) -> Message {
    hub(Msg::Form(message))
}

pub(super) fn alert<'a>(told: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(told).size(12).color(theme::colors().red).into()
}

fn open_folder<'a>(root: &Path) -> Element<'a, Message> {
    let ask = hub(Msg::Ask(Request::OpenFolder(root.to_path_buf())));
    press("Open Folder", Some(ask)).into()
}

pub(super) fn listed<'a>(title: &'a str, paths: &'a [String]) -> Column<'a, Message> {
    let heading = column![text(title).size(13)].spacing(3);
    paths
        .iter()
        .fold(heading, |all, path| all.push(muted(path)))
}

fn template<'a>(
    label: &'a str,
    offered: ProjectTemplate,
    chosen: ProjectTemplate,
    named: &'a str,
) -> Element<'a, Message> {
    let message = Some(form(Form::Template(offered)));
    if offered == chosen {
        primary(label, message).name(named).into()
    } else {
        press(label, message).into()
    }
}

fn stopped<'a>(root: &Path, report: &'a Report) -> Element<'a, Message> {
    let mut body = column![].spacing(10);
    if let Some(stop) = &report.stopped {
        body = body.push(place(&stop.path)).push(alert(stop.why.as_str()));
    }
    if report.staging_left {
        body = body.push(alert(
            "A temporary file could not be removed from the folder.",
        ));
    }
    body = body
        .push(listed("Created", &report.published))
        .push(listed("Missing", &report.missing))
        .push(text("What was created is kept. Nothing was replaced or deleted.").size(13));
    let buttons = Vec::from([
        primary("Retry", Some(form(Form::Retry))).into(),
        press("Edit Form", Some(form(Form::Revise))).into(),
        open_folder(root),
    ]);
    page("The project was not completed", body.push(leave(buttons)))
}

impl Studio {
    pub(super) fn new_project_page(&self) -> Element<'_, Message> {
        match self.hub.form().attempt() {
            Some(Attempt::Stopped(job, report)) => stopped(job.root(), report),
            Some(Attempt::Lost(root)) => {
                let told = "The worker that was writing the project was lost. What was written is not known.";
                let body = column![place(root), text(told).size(13)].spacing(10);
                let buttons = Vec::from([
                    open_folder(root),
                    press("Edit Form", Some(form(Form::Revise))).into(),
                ]);
                page("The project may be incomplete", body.push(leave(buttons)))
            }
            Some(Attempt::Running { .. }) => self.publishing_page(),
            None => self.form_page(),
        }
    }

    /// Writing has no Cancel: what was confirmed runs to its report.
    pub(super) fn publishing_page(&self) -> Element<'_, Message> {
        let mut body = column![text("Writing the project files…").size(13)].spacing(10);
        if let Some(Attempt::Running { root, .. }) = self.hub.form().attempt() {
            body = body.push(place(root));
        }
        page("Creating the project", body)
    }

    fn form_page(&self) -> Element<'_, Message> {
        let held = self.hub.form();
        let name = text_input("My Game", held.name())
            .id(NAME_ID)
            .on_input(|typed| form(Form::Name(typed)))
            .on_submit(form(Form::Create))
            .size(13)
            .padding(6);
        let location = match self.hub.new_parent() {
            Some(parent) => place(parent),
            None => muted("No folder chosen").into(),
        };
        let browse = press("Browse…", Some(hub(Msg::ChooseParent))).name("Browse parent location");
        let chosen = held.template();
        let templates = row![
            template(
                "Blank 2D",
                ProjectTemplate::Blank2D,
                chosen,
                "Blank 2D, selected"
            ),
            template(
                "Blank 3D",
                ProjectTemplate::Blank3D,
                chosen,
                "Blank 3D, selected"
            ),
        ]
        .spacing(8);
        let mut body = column![
            text("Project Name").size(13),
            crate::access::field("Project Name", name),
            text("Parent Location").size(13),
            row![column![location].width(Fill), browse].spacing(8),
            templates,
        ]
        .spacing(8);
        let checked = held.checked();
        match checked {
            Ok(target) => {
                let files = OUTPUTS.iter().copied().chain([target.manifest_name()]);
                let files = files.fold(column![].spacing(3), |all, file| all.push(muted(file)));
                body = body
                    .push(text("Project file").size(13))
                    .push(place(&target.manifest_path()))
                    .push(text("Files to be created").size(13))
                    .push(files);
            }
            Err(problem @ (Problem::NoName | Problem::NoParent)) => {
                body = body.push(muted(problem.message()));
            }
            Err(problem) => {
                body = body.push(alert(problem.message()));
                if problem == Problem::Occupied
                    && let Some(parent) = self.hub.new_parent()
                {
                    body = body.push(open_folder(&parent.join(held.name())));
                }
            }
        }
        if let Some(why) = held.refused() {
            body = body.push(alert(why));
        }
        if !held.ready() {
            body = body.push(self.catalog_panel());
        }
        let creatable = checked.is_ok() && held.ready();
        let create = primary("Create", creatable.then(|| form(Form::Create)));
        let cancel = press("Cancel", Some(hub(Msg::Cancel)));
        page(
            "New Project",
            body.push(row![create, cancel].spacing(8).wrap()),
        )
    }

    /// What a form without a catalog that serves offers.
    fn catalog_panel(&self) -> Element<'_, Message> {
        if !self.hub.form().looked() {
            return muted("Reading the stored catalog…").into();
        }
        let asking = self.reference.busy();
        let prepare = (!asking).then_some(Message::Reference(reference::Msg::Prepare));
        let mut buttons = row![press("Prepare Godot 4.8 catalog", prepare)].spacing(8);
        if asking {
            let cancel = Message::Reference(reference::Msg::Cancel);
            buttons = buttons.push(press("Cancel Preparing", Some(cancel)));
        }
        let told = "Creating a project needs a catalog of a Godot 4.8 engine, and none is stored.";
        let mut body = column![text(told).size(13), buttons].spacing(8);
        if let Some(why) = &self.reference.failed {
            body = body.push(alert(why.as_str()));
        }
        body.into()
    }
}
