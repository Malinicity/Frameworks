//! Open Recent: a bounded list of documents that were opened or saved.

use super::{Action, Dialog, Purpose};
use crate::storage::{self, StoreError, recent};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};

pub(super) struct Recents {
    file: Option<PathBuf>,
    paths: Vec<PathBuf>,
    /// The stored list has been read, or was found unusable.
    loaded: bool,
    writing: bool,
    /// The list changed while a write was in flight.
    stale: bool,
}

impl Recents {
    /// The list is kept next to the recovery folder, in the user's state folder.
    pub(super) fn new(drafts: Option<&Path>) -> Self {
        Self {
            file: drafts
                .and_then(Path::parent)
                .map(|state| state.join("recent.txt")),
            paths: Vec::new(),
            loaded: false,
            writing: false,
            stale: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub available: bool,
}

#[derive(Clone, Debug)]
pub enum Event {
    Loaded(Result<Vec<PathBuf>, StoreError>),
    Stored(Result<(), StoreError>),
    Checked(u64, Vec<Item>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecentChoice {
    Open(usize),
    Remove(usize),
    Clear,
}

/// The list as it is offered. Clearing asks once more on the same button.
#[derive(Clone, Debug)]
pub struct RecentList {
    request: u64,
    items: Vec<Item>,
    checking: bool,
    armed: bool,
}

impl RecentList {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub const fn checking(&self) -> bool {
        self.checking
    }

    pub const fn armed(&self) -> bool {
        self.armed
    }
}

impl Studio {
    pub(in crate::studio) fn load_recent(&mut self) -> Task<Message> {
        let Some(file) = self.files.recents.file.clone() else {
            return Task::none();
        };
        let lost = Action::Recent(Event::Loaded(Err(StoreError::Interrupted)));
        self.background(lost, move || {
            Action::Recent(Event::Loaded(recent::read(&file)))
        })
    }

    /// Put a document that was just opened or saved at the front of the list.
    pub(super) fn note_recent(&mut self, path: &Path) -> Task<Message> {
        let paths = &mut self.files.recents.paths;
        paths.retain(|known| {
            known != path && storage::compare_files(known, path) != storage::Alias::Same
        });
        paths.insert(0, path.to_path_buf());
        paths.truncate(recent::MAX_ENTRIES);
        self.store_recent()
    }

    fn store_recent(&mut self) -> Task<Message> {
        let recents = &mut self.files.recents;
        let Some(file) = recents.file.clone() else {
            return Task::none();
        };
        if recents.writing || !recents.loaded {
            recents.stale = true;
            return Task::none();
        }
        recents.writing = true;
        recents.stale = false;
        let paths = recents.paths.clone();
        let lost = Action::Recent(Event::Stored(Err(StoreError::Interrupted)));
        self.background(lost, move || {
            Action::Recent(Event::Stored(recent::write(&file, &paths)))
        })
    }

    pub(super) fn recent_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Loaded(result) => {
                let recents = &mut self.files.recents;
                recents.loaded = true;
                match result {
                    Ok(stored) => {
                        // Anything noted before the read finished stays in front.
                        for path in stored {
                            if !recents.paths.contains(&path) {
                                recents.paths.push(path);
                            }
                        }
                        recents.paths.truncate(recent::MAX_ENTRIES);
                    }
                    Err(_unusable) => {
                        self.status = "The list of recent documents could not be read";
                    }
                }
                if self.files.recents.stale {
                    return self.store_recent();
                }
                Task::none()
            }
            Event::Stored(result) => {
                self.files.recents.writing = false;
                if result.is_err() {
                    self.status = "The list of recent documents could not be updated";
                }
                if self.files.recents.stale {
                    return self.store_recent();
                }
                Task::none()
            }
            Event::Checked(request, items) => {
                if let Some(Dialog::Recent(list)) = &mut self.files.dialog
                    && list.request == request
                {
                    list.items = items;
                    list.checking = false;
                }
                Task::none()
            }
        }
    }

    pub(super) fn show_recent(&mut self) -> Task<Message> {
        let Some(request) = self.files.next_operation() else {
            self.status = visual::graph::GraphError::Exhausted.message();
            return Task::none();
        };
        let items: Vec<Item> = self
            .files
            .recents
            .paths
            .iter()
            .map(|path| Item {
                path: path.clone(),
                available: true,
            })
            .collect();
        self.files.dialog = Some(Dialog::Recent(RecentList {
            request,
            items: items.clone(),
            checking: !items.is_empty(),
            armed: false,
        }));
        if items.is_empty() {
            return Task::none();
        }
        // A disconnected drive can take seconds to answer.
        let lost = Action::Recent(Event::Checked(request, items.clone()));
        self.background(lost, move || {
            let mut items = items;
            for item in &mut items {
                item.available = item.path.is_file();
            }
            Action::Recent(Event::Checked(request, items))
        })
    }

    pub(super) fn recent_choice(&mut self, choice: RecentChoice) -> Task<Message> {
        let Some(Dialog::Recent(list)) = &mut self.files.dialog else {
            return Task::none();
        };
        match choice {
            RecentChoice::Open(index) => {
                let Some(path) = list.items.get(index).map(|item| item.path.clone()) else {
                    return Task::none();
                };
                self.open_path(&path)
            }
            RecentChoice::Remove(index) => {
                if index >= list.items.len() {
                    return Task::none();
                }
                let removed = list.items.remove(index);
                list.armed = false;
                self.files
                    .recents
                    .paths
                    .retain(|path| *path != removed.path);
                self.store_recent()
            }
            RecentChoice::Clear if !list.armed => {
                list.armed = !list.items.is_empty();
                Task::none()
            }
            RecentChoice::Clear => {
                list.items.clear();
                list.armed = false;
                self.files.recents.paths.clear();
                self.store_recent()
            }
        }
    }

    /// Open a known path through the same chooser admission as File > Open,
    /// so a failure is shown where another file can be picked.
    pub(in crate::studio) fn open_path(&mut self, path: &Path) -> Task<Message> {
        let chooser = self.browse(Purpose::Open);
        let Some(Dialog::Browse(browser)) = &mut self.files.dialog else {
            return chooser;
        };
        browser.preset(path);
        Task::batch([chooser, self.submit_dialog()])
    }
}
