//! The integrated file chooser: one folder listing and one file name.

mod listing;
mod purpose;

pub use listing::Listing;
pub use purpose::Purpose;
pub(super) use purpose::engine_project;

use super::{Action, Dialog, NAME_ID};
use crate::storage::{self, StoreError, creatable};
use crate::studio::{Message, Studio};
use iced::Task;
use iced::widget::operation;
use listing::list;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A file picked again within this long is opened, as a double click does in the
/// file dialogs of the system.
const AGAIN: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub folder: bool,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Browser {
    purpose: Purpose,
    folder: PathBuf,
    location: String,
    name: String,
    entries: Vec<Entry>,
    more: usize,
    unreadable: usize,
    generation: u64,
    busy: bool,
    error: Option<&'static str>,
    line: Option<usize>,
    /// What the error is about, when its message cannot say it.
    told: Option<String>,
    /// The recent project whose row a located project takes.
    replacing: Option<PathBuf>,
    /// A save that may be the first graph of a project, which is said first.
    first_graph: bool,
    /// When a file of the list was last picked.
    picked: Option<Instant>,
}

impl Browser {
    pub const fn purpose(&self) -> Purpose {
        self.purpose
    }

    pub const fn first_graph(&self) -> bool {
        self.first_graph
    }

    pub(super) const fn say_first_graph(&mut self, said: bool) {
        self.first_graph = said;
    }

    pub(super) fn replacing(&self) -> Option<&Path> {
        self.replacing.as_deref()
    }

    pub fn location(&self) -> &str {
        &self.location
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub const fn busy(&self) -> bool {
        self.busy
    }

    pub const fn error(&self) -> Option<(&'static str, Option<usize>)> {
        match self.error {
            Some(message) => Some((message, self.line)),
            None => None,
        }
    }

    pub(super) fn fail(&mut self, message: &'static str, line: Option<usize>) {
        self.busy = false;
        self.error = Some(message);
        self.line = line;
        self.told = None;
    }

    /// Refuse what was read, saying once what of it is wrong.
    pub(super) fn refuse(&mut self, error: StoreError) {
        self.fail(error.message(), error.line());
        self.told = error.told();
    }

    pub fn told(&self) -> Option<&str> {
        self.told.as_deref()
    }

    pub(super) fn awaits(&self, generation: u64) -> bool {
        self.busy && self.generation == generation
    }

    pub(super) fn wait(&mut self) -> u64 {
        self.busy = true;
        self.error = None;
        self.generation
    }

    pub const fn omitted(&self) -> (usize, usize) {
        (self.more, self.unreadable)
    }

    pub(super) fn listed(&mut self, generation: u64, result: Result<Listing, StoreError>) {
        if generation != self.generation {
            return;
        }
        match result {
            Ok(listing) => {
                self.entries = listing.entries;
                self.more = listing.more;
                self.unreadable = listing.unreadable;
            }
            Err(error) => {
                self.entries.clear();
                self.more = 0;
                self.unreadable = 0;
                self.fail(error.message(), None);
            }
        }
    }

    /// Fill the form with a known file.
    pub(super) fn preset(&mut self, path: &Path) {
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            self.folder = folder.to_path_buf();
            self.location = storage::display(folder);
            self.name = name.to_string_lossy().into_owned();
        }
    }

    /// The path named by the form. Saving adds the document extension. A project
    /// is only opened from what is already there, named in full.
    pub(super) fn target(&self) -> Result<PathBuf, StoreError> {
        // The name is used exactly as typed; an unusable one is refused.
        let name = self.name.as_str();
        let wanted = self.purpose.extensions();
        if wanted.is_empty() {
            let folder = match name {
                "" => self.folder.clone(),
                name => self.folder.join(name),
            };
            let made = matches!(self.purpose, Purpose::Source { .. })
                && creatable(name)
                && self.folder.is_dir()
                && !folder.exists();
            return if folder.is_dir() || made {
                Ok(folder)
            } else {
                Err(StoreError::NotFound)
            };
        }
        let saving = self.purpose.writes();
        if name.trim().is_empty() || (saving && !creatable(name)) {
            return Err(StoreError::InvalidPath);
        }
        let path = self.folder.join(name);
        let taken = self.purpose.takes(&path);
        if matches!(self.purpose, Purpose::Manifest | Purpose::Locate) {
            if !taken {
                return Err(StoreError::InvalidPath);
            }
            if !path.is_file() {
                return Err(StoreError::NotFound);
            }
        }
        if saving
            && !taken
            && let Some(extension) = wanted.first()
        {
            let mut named = std::ffi::OsString::from(name);
            named.push(".");
            named.push(extension);
            return Ok(self.folder.join(named));
        }
        Ok(path)
    }
}

impl Studio {
    pub(in crate::studio) fn browse(&mut self, purpose: Purpose) -> Task<Message> {
        let (folder, name) = match purpose {
            Purpose::SaveTemplate | Purpose::InsertTemplate => {
                let drafts = self.files.drafts.folder.as_deref();
                let Some(folder) = drafts.map(|held| held.with_file_name("templates")) else {
                    self.status = "There is no state folder to keep templates in";
                    return Task::none();
                };
                if let Err(error) = std::fs::create_dir_all(&folder) {
                    self.status = storage::classify(&error).message();
                    return Task::none();
                }
                let name = match purpose {
                    Purpose::SaveTemplate => self.template_name(),
                    _ => String::new(),
                };
                (folder, name)
            }
            Purpose::Open
            | Purpose::Compare { .. }
            | Purpose::Manifest
            | Purpose::Folder
            | Purpose::Import
            | Purpose::ImportFile
            | Purpose::Locate
            | Purpose::Rows { .. } => (self.files.folder.clone(), String::new()),
            Purpose::Parent => {
                let chosen = self.hub.new_parent().map(Path::to_path_buf);
                let folder = match chosen {
                    Some(chosen) => chosen,
                    None => self.files.folder.clone(),
                };
                (folder, String::new())
            }
            Purpose::Content { .. } => (self.files.folder.clone(), String::from("content.rs")),
            Purpose::Profile => (self.files.folder.clone(), String::from("profile.csv")),
            Purpose::Source { .. } => (self.files.folder.clone(), String::new()),
            Purpose::Report => (self.files.folder.clone(), String::from("issue.md")),
            Purpose::Copy { key } => {
                let Some(document) = self.workspace.get(key) else {
                    return Task::none();
                };
                (self.copy_folder(), document.name().to_owned())
            }
            Purpose::Save { key, .. } => {
                let Some(document) = self.workspace.get(key) else {
                    return Task::none();
                };
                match document.path() {
                    Some(path) => (
                        match path.parent() {
                            Some(parent) => parent.to_path_buf(),
                            None => self.files.folder.clone(),
                        },
                        match path.file_name() {
                            Some(name) => name.to_string_lossy().into_owned(),
                            None => String::new(),
                        },
                    ),
                    None => (self.files.folder.clone(), document.name().to_owned()),
                }
            }
        };
        let Some(generation) = self.files.next_operation() else {
            self.status = visual::graph::GraphError::Exhausted.message();
            return Task::none();
        };
        self.files.dialog = Some(Dialog::Browse(Browser {
            purpose,
            location: storage::display(&folder),
            folder: folder.clone(),
            name,
            entries: Vec::new(),
            more: 0,
            unreadable: 0,
            generation,
            busy: false,
            error: None,
            line: None,
            told: None,
            replacing: None,
            first_graph: false,
            picked: None,
        }));
        self.mark_first_graph();
        Task::batch([
            self.background(
                Action::Listed(generation, Err(StoreError::Interrupted)),
                move || Action::Listed(generation, list(&folder, purpose)),
            ),
            operation::focus(NAME_ID),
        ])
    }

    /// Ask for the file of a project that was not found. With `replacing`, what
    /// is opened takes the row of that recent project.
    pub(in crate::studio) fn locate_project(
        &mut self,
        replacing: Option<PathBuf>,
    ) -> Task<Message> {
        let listing = self.browse(Purpose::Locate);
        if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
            browser.replacing = replacing;
        }
        listing
    }

    pub(super) fn browse_action(&mut self, action: Action) -> Task<Message> {
        let Some(Dialog::Browse(browser)) = &mut self.files.dialog else {
            return Task::none();
        };
        if browser.busy {
            return Task::none();
        }
        let folder = match action {
            Action::Location(value) => {
                browser.location = value;
                return Task::none();
            }
            Action::Name(value) => {
                browser.name = value;
                browser.error = None;
                return Task::none();
            }
            Action::Choose(entry) if !entry.folder => {
                let again = browser.name == entry.name
                    && browser.picked.is_some_and(|at| at.elapsed() < AGAIN);
                browser.name = entry.name;
                browser.error = None;
                browser.picked = (!again).then(Instant::now);
                return if again {
                    self.dispatch(Action::Submit)
                } else {
                    Task::none()
                };
            }
            Action::Choose(entry) if entry.name == ".." => match browser.folder.parent() {
                Some(parent) => parent.to_path_buf(),
                None => return Task::none(),
            },
            Action::Choose(entry) => browser.folder.join(entry.name),
            Action::Go => PathBuf::from(browser.location.trim()),
            _ => return Task::none(),
        };
        let Some(generation) = self.files.operations.checked_add(1) else {
            browser.fail(visual::graph::GraphError::Exhausted.message(), None);
            return Task::none();
        };
        self.files.operations = generation;
        browser.generation = generation;
        browser.location = storage::display(&folder);
        browser.folder = folder.clone();
        let purpose = browser.purpose;
        browser.entries.clear();
        browser.picked = None;
        browser.more = 0;
        browser.unreadable = 0;
        browser.error = None;
        self.background(
            Action::Listed(generation, Err(StoreError::Interrupted)),
            move || Action::Listed(generation, list(&folder, purpose)),
        )
    }
}

impl Studio {
    /// What a template of the selection is offered to be called.
    fn template_name(&self) -> String {
        let graph = self.workspace.session().graph();
        let frame = self.selected_frame.and_then(|id| graph.frame(id));
        match frame {
            Some(frame) if creatable(frame.title()) => frame.title().to_owned(),
            _ => String::from("Template"),
        }
    }
}
