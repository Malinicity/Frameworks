//! The integrated file chooser: one folder listing and one file name.

use super::{Action, After, Dialog, NAME_ID};
use crate::storage::manifest::PROJECT_EXTENSION;
use crate::storage::{self, EXTENSION, StoreError, creatable};
use crate::studio::{Message, Studio};
use iced::Task;
use iced::widget::operation;
use std::path::{Path, PathBuf};

/// Entries shown for one folder. A file beyond them opens by typing its name.
const MAX_ENTRIES: usize = 2_000;
/// What programs of spreadsheets call the text they export.
const SHEETS: [&str; 3] = ["csv", "tsv", "txt"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Open,
    /// Another version of this document, to compare with it.
    Compare {
        key: u64,
    },
    /// The file of the project to open.
    Manifest,
    /// The folder to open as it is.
    Folder,
    /// The engine project to bring in.
    Import,
    /// Where a new project is made.
    Parent,
    /// The project file that stands for one that was not found.
    Locate,
    /// A spreadsheet with the rows of this table.
    Rows {
        key: u64,
        table: visual::graph::SymbolId,
    },
    Save {
        key: u64,
        after: After,
    },
    SaveTemplate,
    InsertTemplate,
    /// Where the compiler writes the dialogues of this document.
    Content {
        key: u64,
    },
}

impl Purpose {
    /// The extensions of the files that are listed and taken. A folder is asked
    /// for with none.
    const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Folder | Self::Import | Self::Parent => &[],
            Self::Manifest | Self::Locate => &[PROJECT_EXTENSION],
            Self::Rows { .. } => &SHEETS,
            Self::Content { .. } => &["rs"],
            Self::Open
            | Self::Compare { .. }
            | Self::Save { .. }
            | Self::SaveTemplate
            | Self::InsertTemplate => &[EXTENSION],
        }
    }
}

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
}

impl Browser {
    pub const fn purpose(&self) -> Purpose {
        self.purpose
    }

    pub const fn first_graph(&self) -> bool {
        self.first_graph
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
            return if folder.is_dir() {
                Ok(folder)
            } else {
                Err(StoreError::NotFound)
            };
        }
        let saving = matches!(
            self.purpose,
            Purpose::Content { .. } | Purpose::Save { .. } | Purpose::SaveTemplate
        );
        if name.trim().is_empty() || (saving && !creatable(name)) {
            return Err(StoreError::InvalidPath);
        }
        let path = self.folder.join(name);
        let has_extension = path.extension().is_some_and(|value| {
            let mut wanted = wanted.iter();
            wanted.any(|known| value.eq_ignore_ascii_case(known))
        });
        if matches!(self.purpose, Purpose::Manifest | Purpose::Locate) {
            if !has_extension {
                return Err(StoreError::InvalidPath);
            }
            if !path.is_file() {
                return Err(StoreError::NotFound);
            }
        }
        if saving
            && !has_extension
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

/// One folder as the chooser shows it, with what it had to leave out.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    entries: Vec<Entry>,
    /// Folders and documents beyond the display limit.
    more: usize,
    /// Entries the operating system refused to describe.
    unreadable: usize,
}

fn list(folder: &Path, purpose: Purpose) -> Result<Listing, StoreError> {
    let read = std::fs::read_dir(folder).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => StoreError::NotFound,
        std::io::ErrorKind::PermissionDenied => StoreError::Denied,
        _ => StoreError::Io,
    })?;
    let wanted = purpose.extensions();
    let mut listing = Listing::default();
    for item in read {
        let Ok(item) = item else {
            listing.unreadable += 1;
            continue;
        };
        let path = item.path();
        let is_folder = path.is_dir();
        let document = path.extension().is_some_and(|value| {
            let mut wanted = wanted.iter();
            wanted.any(|known| value.eq_ignore_ascii_case(known))
        });
        let name = item.file_name().to_string_lossy().into_owned();
        if (is_folder && !name.starts_with('.')) || (!is_folder && document) {
            listing.entries.push(Entry {
                folder: is_folder,
                name,
            });
        }
    }
    // Sorted before it is bounded, so what is shown does not depend on the
    // order in which the filesystem enumerates.
    listing
        .entries
        .sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.name.cmp(&b.name)));
    listing.more = listing.entries.len().saturating_sub(MAX_ENTRIES);
    listing.entries.truncate(MAX_ENTRIES);
    Ok(listing)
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
            first_graph: matches!(purpose, Purpose::Save { .. }) && self.graphless(),
        }));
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
                browser.name = entry.name;
                browser.error = None;
                return Task::none();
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
