//! The integrated file chooser: one folder listing and one file name.

use super::{Action, After, Dialog, NAME_ID};
use crate::storage::{self, EXTENSION, StoreError};
use crate::studio::{Message, Studio};
use iced::Task;
use iced::widget::operation;
use std::path::{Path, PathBuf};

/// Entries shown for one folder. A file beyond them opens by typing its name.
const MAX_ENTRIES: usize = 2_000;
/// What programs of spreadsheets call the text they export.
const SHEETS: [&str; 3] = ["csv", "tsv", "txt"];
const RESERVED: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Stems that Windows resolves to devices, whatever extension follows them.
const DEVICES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "com¹", "com²", "com³", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8",
    "lpt9", "lpt¹", "lpt²", "lpt³",
];

/// Whether the filesystem would create a file with exactly this name.
fn creatable(name: &str) -> bool {
    let stem = match name.split_once('.') {
        Some((stem, _)) => stem,
        None => name,
    };
    !name.is_empty()
        && !name.contains(RESERVED)
        && !name.contains(char::is_control)
        && !name.ends_with(['.', ' '])
        && !name.starts_with(' ')
        && !DEVICES
            .iter()
            .any(|device| stem.trim_end().eq_ignore_ascii_case(device))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Open,
    /// Another version of this document, to compare with it.
    Compare {
        key: u64,
    },
    /// The folder of a project, or the name of a new one inside it.
    Project,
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
}

impl Browser {
    pub const fn purpose(&self) -> Purpose {
        self.purpose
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

    /// The path named by the form. Saving adds the document extension.
    pub(super) fn target(&self) -> Result<PathBuf, StoreError> {
        // The name is used exactly as typed; an unusable one is refused.
        let name = self.name.as_str();
        if self.purpose == Purpose::Project {
            return match name {
                "" => Ok(self.folder.clone()),
                name if creatable(name) => Ok(self.folder.join(name)),
                _ => Err(StoreError::InvalidPath),
            };
        }
        let sources = matches!(self.purpose, Purpose::Content { .. });
        let saving =
            sources || matches!(self.purpose, Purpose::Save { .. } | Purpose::SaveTemplate);
        let extension = if sources { "rs" } else { EXTENSION };
        if name.trim().is_empty() || (saving && !creatable(name)) {
            return Err(StoreError::InvalidPath);
        }
        let path = self.folder.join(name);
        let has_extension = path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case(extension));
        if saving && !has_extension {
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
    let wanted: &[&str] = match purpose {
        Purpose::Rows { .. } => &SHEETS,
        Purpose::Content { .. } => &["rs"],
        _ => &[EXTENSION],
    };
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
            Purpose::Open | Purpose::Compare { .. } | Purpose::Project | Purpose::Rows { .. } => {
                (self.files.folder.clone(), String::new())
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
        }));
        Task::batch([
            self.background(
                Action::Listed(generation, Err(StoreError::Interrupted)),
                move || Action::Listed(generation, list(&folder, purpose)),
            ),
            operation::focus(NAME_ID),
        ])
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
