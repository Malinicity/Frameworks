//! The installer window: licence, folder, requirements, installation and end.

use super::chrome::{self, action, page, pages, sheet};
use super::install::{self, Before, Choice, Hands};
use super::payload::Payload;
use super::places::Places;
use super::plan::{self, Plan};
use super::process::CANCELLED;
use crate::{caption, theme};
use iced::widget::{checkbox, column, text, text_input};
use iced::{Element, Fill, Task};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the window is opened with.
#[derive(Clone, Debug)]
pub(super) struct Opened {
    pub places: Places,
    pub before: Before,
    pub payload: Arc<Payload>,
    /// The installer file, which answers what the machine lacks.
    pub program: PathBuf,
    pub folder: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    License,
    Folder,
    Requirements,
    Working,
    Done,
}

#[derive(Debug)]
struct Setup {
    opened: Opened,
    step: Step,
    license: String,
    folder: String,
    shortcut: bool,
    agreed: bool,
    accepted: bool,
    /// What the machine lacks, while it is not being asked.
    plan: Option<Plan>,
    /// Asked to continue without what is missing.
    confirming: bool,
    refused: String,
    lines: Vec<String>,
    told: Result<Vec<String>, String>,
    cancel: Arc<AtomicBool>,
    closing: bool,
    launch: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    /// Something was pressed on the bar or the edges of the window.
    Bar(caption::Action),
    Agree(bool),
    Folder(String),
    Shortcut(bool),
    Accept(bool),
    Back,
    Next,
    Checked(Plan),
    CheckAgain,
    Copy,
    Line(String),
    Finished(Result<Vec<String>, String>),
    Launch(bool),
    Cancel,
    Close,
}

impl Setup {
    fn check(&mut self) -> Task<Msg> {
        self.plan = None;
        self.confirming = false;
        let opened = self.opened.clone();
        let folder = PathBuf::from(&self.folder);
        let unchecked = Msg::Checked(Plan::of(None, &opened.places, Path::new("/")));
        chrome::away(
            move |send| {
                let report = plan::report(&opened.program, &folder);
                let plan = Plan::of(report.as_deref(), &opened.places, Path::new("/"));
                // Nobody listens once the window is closed.
                _ = send.unbounded_send(Msg::Checked(plan));
            },
            unchecked,
        )
    }

    fn install(&mut self, plan: Plan) -> Task<Msg> {
        self.step = Step::Working;
        let opened = self.opened.clone();
        let cancel = Arc::clone(&self.cancel);
        let choice = Choice {
            folder: PathBuf::from(&self.folder),
            shortcut: self.shortcut,
            downloads: self.accepted,
        };
        chrome::away(
            move |send| {
                let mut say = |line: &str| _ = send.unbounded_send(Msg::Line(line.to_owned()));
                let mut hands = Hands {
                    places: &opened.places,
                    before: opened.before,
                    cancel: &cancel,
                    say: &mut say,
                };
                let told = hands.install(&opened.payload, &choice, &plan);
                _ = send.unbounded_send(Msg::Finished(told));
            },
            Msg::Finished(Err(String::from("The installation could not be started"))),
        )
    }

    fn next(&mut self) -> Task<Msg> {
        match self.step {
            Step::License if self.agreed => self.step = Step::Folder,
            Step::Folder => match install::admit(&self.opened.places, Path::new(&self.folder)) {
                Ok(()) => {
                    self.refused.clear();
                    self.step = Step::Requirements;
                    return self.check();
                }
                Err(why) => self.refused = why,
            },
            Step::Requirements => {
                let Some(plan) = self.plan.clone() else {
                    return Task::none();
                };
                let without = (plan.installs() && !self.accepted) || !plan.system.is_empty();
                if without && !self.confirming {
                    self.confirming = true;
                } else {
                    return self.install(plan);
                }
            }
            Step::Done => return self.finish(),
            Step::License | Step::Working => {}
        }
        Task::none()
    }

    fn finish(&mut self) -> Task<Msg> {
        if self.launch && self.told.is_ok() {
            let program = Path::new(&self.folder).join("editor");
            // The window is closing: there is no place to say it did not start.
            _ = std::process::Command::new(program).spawn();
        }
        iced::exit()
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Bar(caption::Action::Close) => return self.update(Msg::Close),
            Msg::Bar(action) => return caption::perform(action),
            Msg::Agree(held) => self.agreed = held,
            Msg::Folder(held) => self.folder = held,
            Msg::Shortcut(held) => self.shortcut = held,
            Msg::Accept(held) => {
                self.accepted = held;
                self.confirming = false;
            }
            Msg::Launch(held) => self.launch = held,
            Msg::Back => {
                self.confirming = false;
                self.step = match self.step {
                    Step::Requirements => Step::Folder,
                    _ => Step::License,
                };
            }
            Msg::Next => return self.next(),
            Msg::Checked(plan) => self.plan = Some(plan),
            Msg::CheckAgain => return self.check(),
            Msg::Copy => {
                if let Some(command) = self.plan.as_ref().and_then(Plan::command) {
                    return iced::clipboard::write(command);
                }
            }
            Msg::Line(line) => self.lines.push(line),
            Msg::Finished(told) => {
                self.told = told;
                self.step = Step::Done;
                if self.closing {
                    return iced::exit();
                }
            }
            // The work ends what it runs and then tells it is over.
            Msg::Cancel => self.cancel.store(true, Ordering::Release),
            Msg::Close if self.step == Step::Working => {
                self.closing = true;
                self.cancel.store(true, Ordering::Release);
            }
            Msg::Close => return iced::exit(),
        }
        Task::none()
    }

    fn license(&self) -> Element<'_, Msg> {
        let body = column![
            text("Frameworks is given under this licence.").size(13),
            pages(self.license.clone()),
            checkbox(self.agreed)
                .label("I accept the agreement")
                .on_toggle(Msg::Agree)
                .text_size(13),
        ]
        .spacing(10);
        let foot = Vec::from([
            action("Cancel", Some(Msg::Close), false),
            action("Next", self.agreed.then_some(Msg::Next), true),
        ]);
        page("License Agreement", body.into(), foot)
    }

    fn destination(&self) -> Element<'_, Msg> {
        let body = column![
            text("Frameworks is installed into this folder, only for you.").size(13),
            text_input("Folder", &self.folder)
                .on_input(Msg::Folder)
                .on_submit(Msg::Next)
                .size(13)
                .padding(7),
            checkbox(self.shortcut)
                .label("Create a desktop shortcut")
                .on_toggle(Msg::Shortcut)
                .text_size(13),
            text(self.refused.as_str())
                .size(12)
                .color(theme::colors().warning),
        ]
        .spacing(12);
        let foot = Vec::from([
            action("Back", Some(Msg::Back), false),
            action("Cancel", Some(Msg::Close), false),
            action("Next", Some(Msg::Next), true),
        ]);
        page("Destination Folder", body.into(), foot)
    }

    fn requirements(&self) -> Element<'_, Msg> {
        let mut foot = Vec::from([
            action("Back", Some(Msg::Back), false),
            action("Cancel", Some(Msg::Close), false),
        ]);
        let mut body = column![text("What building a game needs on this computer").size(13)]
            .spacing(10)
            .width(Fill);
        if let Some(plan) = &self.plan {
            body = body.push(pages(plan.describe()));
            if plan.installs() {
                let accept = checkbox(self.accepted)
                    .label("I accept these license terms. Download and install what is missing")
                    .on_toggle(Msg::Accept)
                    .text_size(13);
                body = body.push(accept);
            }
            if plan.command().is_some() {
                foot.push(action("Copy command", Some(Msg::Copy), false));
            }
            if !plan.system.is_empty() {
                foot.push(action("Check again", Some(Msg::CheckAgain), false));
            }
        } else {
            body = body.push(pages(String::from("Checking this computer...")));
        }
        let mut label = "Install";
        if self.confirming {
            let warned = "Without them Frameworks opens and edits, but cannot build a game. \
                          Continue without installing them?";
            body = body.push(text(warned).size(12).color(theme::colors().warning));
            label = "Continue anyway";
        }
        foot.push(action(
            label,
            self.plan.is_some().then_some(Msg::Next),
            true,
        ));
        page("Requirements", body.into(), foot)
    }

    fn working(&self) -> Element<'_, Msg> {
        let stopping = self.cancel.load(Ordering::Acquire);
        let cancel = (!stopping).then_some(Msg::Cancel);
        let foot = Vec::from([action("Cancel", cancel, false)]);
        page("Installing", sheet(self.lines.join("\n")), foot)
    }

    fn done(&self) -> Element<'_, Msg> {
        let (title, told) = match &self.told {
            Ok(left) if left.is_empty() => (
                "Frameworks is installed",
                String::from("Everything it needs is in place."),
            ),
            Ok(left) => (
                "Frameworks is installed, with something left",
                [
                    &left.join("\n\n"),
                    "\n\nRun this installer again to finish.",
                ]
                .concat(),
            ),
            Err(why) if why == CANCELLED => (
                "Installation cancelled",
                String::from(
                    "What was installed stays listed: run this installer again, or uninstall.",
                ),
            ),
            Err(why) => ("The installation did not finish", why.clone()),
        };
        let mut body = column![pages(told)].spacing(10);
        if self.told.is_ok() {
            let launch = checkbox(self.launch)
                .label("Launch Frameworks")
                .on_toggle(Msg::Launch)
                .text_size(13);
            body = body.push(launch);
        }
        let foot = Vec::from([action("Finish", Some(Msg::Next), true)]);
        page(title, body.into(), foot)
    }

    fn view(&self) -> Element<'_, Msg> {
        chrome::framed("Frameworks Setup", self.shown(), Msg::Bar)
    }

    fn shown(&self) -> Element<'_, Msg> {
        match self.step {
            Step::License => self.license(),
            Step::Folder => self.destination(),
            Step::Requirements => self.requirements(),
            Step::Working => self.working(),
            Step::Done => self.done(),
        }
    }
}

pub(super) fn run(opened: Opened) -> iced::Result {
    let boot = move || {
        let license = opened.payload.text("LICENSE");
        Setup {
            folder: opened.folder.to_string_lossy().into_owned(),
            license: license.into_iter().collect(),
            opened: opened.clone(),
            step: Step::License,
            shortcut: false,
            agreed: false,
            accepted: false,
            plan: None,
            confirming: false,
            refused: String::new(),
            lines: Vec::new(),
            told: Ok(Vec::new()),
            cancel: Arc::default(),
            closing: false,
            launch: true,
        }
    };
    iced::application(boot, Setup::update, Setup::view)
        .subscription(|_| iced::window::close_requests().map(|_| Msg::Close))
        .title("Frameworks Setup")
        .theme(|_: &Setup| theme::theme())
        .default_font(theme::INTERFACE)
        .window(chrome::window())
        .run()
}
