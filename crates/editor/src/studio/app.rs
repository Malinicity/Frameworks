//! The application: what a start reads, and how messages reach the editor.

use super::welcome::{Hub, Request};
use super::{Message, Studio, files, keys, run};
use crate::access::button;
use crate::{caption, theme};
use iced::Element;
use iced::widget::{container, text};
use std::path::{Path, PathBuf};
use visual::graph::GraphError;

/// Said when there is nowhere to keep what outlives the editor.
const NOT_KEPT: &str =
    "No user state folder · preferences, recent documents and recovery are not kept";

pub enum App {
    Ready(Box<Studio>),
    Failed(GraphError),
}

/// The request for the project file a start names, which it may name from the
/// folder of the process. That folder is not changed.
fn named(path: PathBuf) -> Request {
    // A path that cannot be completed is kept as given, and fails where it is read.
    let path = match std::path::absolute(&path) {
        Ok(full) => full,
        Err(_) => path,
    };
    Request::OpenManifest {
        path,
        replacing: None,
    }
}

/// Where a start reads from, and what it was asked to open.
pub(super) struct Sources {
    pub preferences: Option<PathBuf>,
    /// The folder the editor was started in.
    pub folder: Option<PathBuf>,
    pub drafts: Option<PathBuf>,
    /// The list of recent projects.
    pub projects: Option<PathBuf>,
    /// The root `FRAMEWORKS_PROJECT` names.
    pub named: Option<PathBuf>,
    /// The request for the project file the start names.
    pub asked: Option<Request>,
}

impl App {
    pub fn new() -> (Self, iced::Task<Message>) {
        Self::start(None)
    }

    /// Start the editor, asked or not to open the project file at `project`.
    pub fn start(project: Option<PathBuf>) -> (Self, iced::Task<Message>) {
        match Studio::new() {
            Ok(mut studio) => {
                let task = studio.start_from(Sources {
                    preferences: crate::storage::preferences::file(),
                    folder: std::env::current_dir().ok(),
                    drafts: crate::storage::draft::directory(),
                    projects: crate::storage::recent_projects::file(),
                    named: std::env::var_os(run::project::OWN).map(PathBuf::from),
                    asked: project.map(named),
                });
                (Self::Ready(Box::new(studio)), task)
            }
            Err(error) => (Self::Failed(error), iced::Task::none()),
        }
    }

    pub fn update(&mut self, message: Message) -> iced::Task<Message> {
        // The bar of the window asks the desktop itself. Closing from it is
        // closing the window, which may have work to keep first.
        let message = match message {
            Message::Caption(caption::Action::Close) => leave(),
            Message::Caption(action) => return caption::perform(action),
            other => other,
        };
        match self {
            Self::Ready(studio) => {
                let walk = match message {
                    Message::Access(_) => iced::Task::none(),
                    _ => studio.bridge.refresh(),
                };
                let task = studio.update(message);
                iced::Task::batch([task, studio.settle(), walk])
            }
            Self::Failed(_) => match message {
                Message::File(_) => iced::exit(),
                Message::Access(crate::access::Signal::Opened(id)) => {
                    crate::access::open(id, true).map(Message::Access)
                }
                _ => iced::Task::none(),
            },
        }
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        match self {
            Self::Ready(studio) => iced::Subscription::batch([
                studio.sizes.subscription(),
                if studio.records_keys() {
                    iced::event::listen_with(super::bindings::recording)
                } else {
                    iced::event::listen_with(keys::unhandled)
                },
                iced::window::open_events()
                    .map(|id| Message::Access(crate::access::Signal::Opened(id))),
                iced::event::listen_with(crate::access::focused),
                iced::event::listen_with(crate::access::placed),
                if crate::access::active() {
                    iced::event::listen_with(crate::access::stirred)
                } else {
                    iced::Subscription::none()
                },
                iced::window::close_requests().map(|_| leave()),
            ]),
            Self::Failed(_) => iced::Subscription::batch([
                iced::window::open_events()
                    .map(|id| Message::Access(crate::access::Signal::Opened(id))),
                iced::window::close_requests().map(|_| leave()),
            ]),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let shown = match self {
            Self::Ready(studio) => studio.view(),
            Self::Failed(error) => container(text(error.message()).color(theme::colors().red))
                .padding(24)
                .into(),
        };
        caption::framed(
            "Frameworks",
            shown,
            Message::Caption,
            |action, said, glyph| {
                button(glyph)
                    .name(said)
                    .padding(0)
                    .width(caption::BUTTON)
                    .height(caption::HEIGHT)
                    .style(caption::style(action))
                    .on_press(Message::Caption(action))
                    .into()
            },
        )
    }
}

/// Closing the window, however it is asked, is leaving the editor.
fn leave() -> Message {
    Message::File(files::Action::Command(files::FileCommand::Exit))
}

impl Studio {
    /// Take up what a start reads, at the hub. Nothing is written and no
    /// interrupted work is finished: those are asked for by the user. A project
    /// is only activated when the start was asked to open one, or to reopen.
    pub(super) fn start_from(&mut self, from: Sources) -> iced::Task<Message> {
        self.preferences = from.preferences;
        self.load_preferences();
        self.named_project = from.named;
        self.files = files::Files::new(from.folder, from.drafts);
        if self.preferences.is_none() {
            self.status = NOT_KEPT;
        }
        self.load_shortcuts();
        // A file that was asked for wins over reopening.
        let reopen = self
            .startup_project()
            .filter(|_| self.prefs.reopen_last_project)
            .map(|root| Request::Reopen(root.to_path_buf()));
        let recent = self.load_recent();
        let scan = self.scan_drafts(false);
        let scanning = self.files.scans_drafts();
        self.hub = Hub::at_start(from.asked.or(reopen), scanning, from.projects);
        let projects = self.load_projects();
        let sets = self.look_for_sets();
        let start = self.start_up();
        iced::Task::batch([recent, projects, scan, sets, start])
    }

    /// The root a start can offer: the remembered one, else the one the
    /// environment named. Offering it does not activate it.
    pub(in crate::studio) fn startup_project(&self) -> Option<&Path> {
        let remembered = self.prefs.project.as_deref();
        remembered.or(self.named_project.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::{Request, named};
    use std::path::PathBuf;

    #[test]
    fn a_named_project_file_is_found_from_the_folder_of_the_process() -> std::io::Result<()> {
        let folder = std::env::current_dir()?;
        let request = named(PathBuf::from("Game Demo.fwks"));
        let path = folder.join("Game Demo.fwks");
        let expected = Request::OpenManifest {
            path: path.clone(),
            replacing: None,
        };
        assert_eq!(request, expected);
        assert_eq!(named(path), expected);
        assert_eq!(std::env::current_dir()?, folder);
        Ok(())
    }
}
