//! The integrated file chooser: one folder listing and one file name.

use super::{Action, After, Dialog, NAME_ID};
use crate::storage::{self, EXTENSION, StoreError};
use crate::studio::{Message, Studio};
use iced::Task;
use iced::widget::operation;
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 2_000;
const RESERVED: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Stems that Windows resolves to devices, whatever extension follows them.
const DEVICES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Whether the filesystem would create a file with exactly this name.
fn creatable(name: &str) -> bool {
    let stem = match name.split_once('.') {
        Some((stem, _)) => stem,
        None => name,
    };
    !name.is_empty()
        && !name.contains(RESERVED)
        && !name.ends_with('.')
        && !DEVICES
            .iter()
            .any(|device| stem.trim_end().eq_ignore_ascii_case(device))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Open,
    Save { key: u64, after: After },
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
    generation: u64,
    busy: bool,
    error: Option<&'static str>,
    line: Option<usize>,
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
    }

    pub(super) fn awaits(&self, generation: u64) -> bool {
        self.busy && self.generation == generation
    }

    pub(super) fn wait(&mut self) -> u64 {
        self.busy = true;
        self.error = None;
        self.generation
    }

    pub(super) fn listed(&mut self, generation: u64, result: Result<Vec<Entry>, StoreError>) {
        if generation != self.generation {
            return;
        }
        match result {
            Ok(entries) => self.entries = entries,
            Err(error) => {
                self.entries.clear();
                self.fail(error.message(), None);
            }
        }
    }

    /// The path named by the form. Saving adds the document extension.
    pub(super) fn target(&self) -> Result<PathBuf, StoreError> {
        let name = self.name.trim();
        let saving = matches!(self.purpose, Purpose::Save { .. });
        if name.is_empty() || (saving && !creatable(name)) {
            return Err(StoreError::InvalidPath);
        }
        let path = self.folder.join(name);
        let has_extension = path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case(EXTENSION));
        if matches!(self.purpose, Purpose::Save { .. }) && !has_extension {
            let mut named = std::ffi::OsString::from(name);
            named.push(".");
            named.push(EXTENSION);
            return Ok(self.folder.join(named));
        }
        Ok(path)
    }
}

fn list(folder: &Path) -> Result<Vec<Entry>, StoreError> {
    let read = std::fs::read_dir(folder).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => StoreError::NotFound,
        std::io::ErrorKind::PermissionDenied => StoreError::Denied,
        _ => StoreError::Io,
    })?;
    let mut entries = Vec::new();
    for item in read {
        let Ok(item) = item else { continue };
        let path = item.path();
        let is_folder = path.is_dir();
        let document = path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case(EXTENSION));
        let name = item.file_name().to_string_lossy().into_owned();
        if (is_folder && !name.starts_with('.')) || (!is_folder && document) {
            entries.push(Entry {
                folder: is_folder,
                name,
            });
            if entries.len() == MAX_ENTRIES {
                break;
            }
        }
    }
    entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}

impl Studio {
    pub(super) fn browse(&mut self, purpose: Purpose) -> Task<Message> {
        let (folder, name) = match purpose {
            Purpose::Open => (self.files.folder.clone(), String::new()),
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
        self.files.generation = self.files.generation.wrapping_add(1);
        self.files.dialog = Some(Dialog::Browse(Browser {
            purpose,
            location: storage::display(&folder),
            folder: folder.clone(),
            name,
            entries: Vec::new(),
            generation: self.files.generation,
            busy: false,
            error: None,
            line: None,
        }));
        let generation = self.files.generation;
        Task::batch([
            self.background(move || Action::Listed(generation, list(&folder))),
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
        self.files.generation = self.files.generation.wrapping_add(1);
        browser.generation = self.files.generation;
        browser.location = storage::display(&folder);
        browser.folder = folder.clone();
        browser.entries.clear();
        browser.error = None;
        let generation = browser.generation;
        self.background(move || Action::Listed(generation, list(&folder)))
    }
}
