//! The form of a new project and what its publication came to. Everything it
//! shows was checked before it is drawn.

use super::steps::place;
use super::{hub, muted, press, primary, progress};
use crate::access::button;
use crate::studio::view::frame;
use crate::studio::welcome::create::{Attempt, Msg as Form};
use crate::studio::welcome::publish::Report;
use crate::studio::welcome::templates::{ASSETS, OUTPUTS, Problem, ProjectTemplate};
use crate::studio::welcome::{Msg, Request, Step};
use crate::studio::{Message, Studio, reference};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{Column, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use std::path::Path;

const NAME_ID: &str = "frameworks-new-name";
const CARD: u32 = 130;
/// The names of the fields when each takes its own line.
const LABEL: u32 = 110;
const BROWSE: u32 = 96;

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

/// The two letters that stand for what a template makes.
const fn kind(template: ProjectTemplate) -> &'static str {
    match template {
        ProjectTemplate::Blank2D => "2D",
        ProjectTemplate::Blank3D => "3D",
    }
}

fn card<'a>(
    label: &'a str,
    offered: ProjectTemplate,
    chosen: ProjectTemplate,
    named: &'a str,
) -> Element<'a, Message> {
    let thumb = container(text(kind(offered)).size(28))
        .center_x(Fill)
        .center_y(70)
        .style(theme::category);
    let face = column![thumb, text(label).size(13).width(Fill).center()].spacing(6);
    let card = button(face)
        .width(CARD)
        .padding(8)
        .on_press(form(Form::Template(offered)));
    if offered == chosen {
        card.style(theme::selected).name(named).into()
    } else {
        card.style(theme::control).name(label).into()
    }
}

/// What a publication that ended short says, and its answers.
type Ended<'a> = (&'a str, Column<'a, Message>, Vec<Element<'a, Message>>);

fn stopped<'a>(root: &Path, report: &'a Report) -> Ended<'a> {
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
    let answers = Vec::from([
        primary("Retry", Some(form(Form::Retry))).into(),
        press("Edit Form", Some(form(Form::Revise))).into(),
        open_folder(root),
    ]);
    ("The project was not completed", body, answers)
}

fn lost<'a>(root: &Path) -> Ended<'a> {
    let told = "The worker that was writing the project was lost. What was written is not known.";
    let body = column![place(root), text(told).size(13)].spacing(10);
    let answers = Vec::from([
        open_folder(root),
        press("Edit Form", Some(form(Form::Revise))).into(),
    ]);
    ("The project may be incomplete", body, answers)
}

impl Studio {
    /// The page of the window that makes a project, in every state of it.
    pub(super) fn new_window(&self, wide: bool) -> Element<'_, Message> {
        let (middle, foot) = match self.hub.form().attempt() {
            Some(Attempt::Stopped(job, report)) => ended(stopped(job.root(), report)),
            Some(Attempt::Lost(root)) => ended(lost(root)),
            Some(Attempt::Running { .. }) => (
                column![
                    text("Creating the project").size(22),
                    self.publication_body()
                ]
                .spacing(14)
                .padding(16)
                .into(),
                space().into(),
            ),
            None => (self.templates(), self.form_bar(wide)),
        };
        let foot = container(foot)
            .padding([10, 14])
            .width(Fill)
            .style(theme::window_foot);
        let middle = row![
            self.sidebar(Step::New),
            container(space::vertical()).width(1).style(theme::divider),
            middle,
        ]
        .height(Fill);
        self.window_page(self.hub_bar(), middle.into(), foot.into())
    }

    /// Writing has no Cancel: what was confirmed runs to its report.
    pub(super) fn publication_body(&self) -> Element<'_, Message> {
        let mut body = column![text("Writing the project files…").size(13)].spacing(10);
        if let Some(Attempt::Running { root, .. }) = self.hub.form().attempt() {
            body = body.push(place(root));
        }
        body.push(progress::bar()).into()
    }

    /// The templates as cards, and what the chosen one comes to beside them.
    fn templates(&self) -> Element<'_, Message> {
        let held = self.hub.form();
        let chosen = held.template();
        let cards = uniform([
            card(
                "Blank 2D",
                ProjectTemplate::Blank2D,
                chosen,
                "Blank 2D, selected",
            ),
            card(
                "Blank 3D",
                ProjectTemplate::Blank3D,
                chosen,
                "Blank 3D, selected",
            ),
        ])
        .spacing(12.0);
        let (name, told) = match chosen {
            ProjectTemplate::Blank2D => ("Blank 2D", "An empty Godot 4.8 project in 2D."),
            ProjectTemplate::Blank3D => ("Blank 3D", "An empty Godot 4.8 project in 3D."),
        };
        let thumb = container(text(kind(chosen)).size(40))
            .center_x(Fill)
            .center_y(120)
            .style(theme::category);
        let mut about = column![
            thumb,
            text(name).size(14).font(theme::strong()),
            muted(told),
        ]
        .spacing(8);
        match held.checked() {
            Ok(target) => {
                let files = OUTPUTS.iter().copied().chain([target.manifest_name()]);
                let files = files.fold(column![].spacing(3), |all, file| all.push(muted(file)));
                // The first of them only holds the others.
                let assets = ASSETS.iter().skip(1);
                let assets = assets.fold(column![].spacing(3), |all, held| all.push(muted(*held)));
                about = about
                    .push(text("Project file").size(13))
                    .push(place(&target.manifest_path()))
                    .push(text("Files to be created").size(13))
                    .push(files)
                    .push(text("Folders for your pictures and sounds").size(13))
                    .push(assets);
            }
            Err(problem @ (Problem::NoName | Problem::NoParent)) => {
                about = about.push(muted(problem.message()));
            }
            Err(problem) => {
                about = about.push(alert(problem.message()));
                if problem == Problem::Occupied
                    && let Some(parent) = self.hub.new_parent()
                {
                    let open = open_folder(&parent.join(held.name()));
                    about = about.push(uniform([open]).fill());
                }
            }
        }
        if let Some(why) = held.refused() {
            about = about.push(alert(why));
        }
        if !held.ready() {
            about = about.push(self.catalog_panel());
        }
        let about = container(scrollable(about.padding(16)).height(Fill))
            .width(Fill)
            .height(Fill)
            .style(theme::panel);
        row![
            scrollable(container(cards).padding(16).width(Fill))
                .width(Fill)
                .height(Fill),
            about,
        ]
        .into()
    }

    /// Where the project goes and what it is called, then the answers.
    fn form_bar(&self, wide: bool) -> Element<'_, Message> {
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
        let browse = press("Browse…", Some(hub(Msg::ChooseParent)))
            .name("Browse parent location")
            .width(BROWSE);
        // The two fields share what width there is, so they are equal.
        let location = container(location)
            .padding(6)
            .width(Fill)
            .style(theme::panel);
        let name = container(crate::access::field("Project Name", name)).width(Fill);
        let creatable = held.checked().is_ok() && held.ready();
        let create = primary("Create", creatable.then(|| form(Form::Create)));
        let cancel = press("Cancel", Some(hub(Msg::Cancel)));
        let answers = uniform([create, cancel])
            .spacing(8.0)
            .at_least(frame::FOOT_BUTTON);
        let location_label = text("Project Location").size(13);
        let name_label = text("Project Name").size(13);
        if wide {
            row![location_label, location, browse, name_label, name, answers]
                .spacing(10)
                .align_y(iced::Alignment::Center)
                .into()
        } else {
            let first = row![location_label.width(LABEL), location, browse]
                .spacing(8)
                .align_y(iced::Alignment::Center);
            // The space under Browse ends both fields at one x.
            let second = row![name_label.width(LABEL), name, space().width(BROWSE)]
                .spacing(8)
                .align_y(iced::Alignment::Center);
            column![first, second, container(answers).align_right(Fill)]
                .spacing(8)
                .into()
        }
    }

    /// What a form without a catalog that serves offers.
    fn catalog_panel(&self) -> Element<'_, Message> {
        if !self.hub.form().looked() {
            return muted("Reading the stored catalog…").into();
        }
        let asking = self.reference.busy();
        let prepare = (!asking).then_some(Message::Reference(reference::Msg::Prepare));
        let prepare = press("Prepare Godot 4.8 catalog", prepare);
        let mut buttons = uniform([prepare]).fill().spacing(8.0);
        if asking {
            let cancel = Message::Reference(reference::Msg::Cancel);
            buttons = buttons.push(press("Cancel Preparing", Some(cancel)));
        }
        let told = "Creating a project needs a catalog of a Godot 4.8 engine, and none is stored.";
        let warning = text(told).size(13).color(theme::colors().warning);
        let mut body = column![warning, buttons].spacing(8);
        if let Some(why) = &self.reference.failed {
            body = body.push(alert(why.as_str()));
        }
        body.into()
    }
}

/// The report of a publication as the page, and its answers as the bar.
fn ended((title, body, mut answers): Ended<'_>) -> (Element<'_, Message>, Element<'_, Message>) {
    answers.push(press("Back", Some(hub(Msg::Cancel))).into());
    let page = column![frame::category(title), body].spacing(14);
    let page = scrollable(container(page).padding(16).width(Fill))
        .width(Fill)
        .height(Fill);
    let group = uniform(answers).spacing(8.0).at_least(frame::FOOT_BUTTON);
    let answers = container(group).align_right(Fill);
    (page.into(), answers.into())
}
