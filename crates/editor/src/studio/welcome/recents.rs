//! The recent projects of the hub: the list as it is stored, one write of it at
//! a time, and the card of each row, filled by one reading after another.

use super::cards::{self, Card};
use super::rows::Row;
use super::{Msg, Screen};
use crate::storage::recent_projects::{self, Intent, List, Refused, Stored};
use crate::storage::{StoreError, Warning};
use crate::studio::build::project::Folder;
use crate::studio::files::Action;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tests;

const SAVING: &str = "Wait for the recent projects to be saved";
const RESET: &str = "Recent projects list reset";
const REOPENED: &str = "Removed from the list · it is still the project reopened at startup";
const OFFERED: &str = "Removed from the list · it is still offered at startup";

/// Seconds since the Unix epoch.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[derive(Debug, Default)]
pub struct Recents {
    /// Where the list is kept, when there is a state folder.
    file: Option<PathBuf>,
    list: Option<List>,
    /// Why the stored list was not taken.
    refused: Option<Refused>,
    /// A write of the list is running.
    writing: bool,
    /// The latest project opened while it was.
    waiting: Option<Intent>,
    filter: String,
    /// What was read of each root.
    cards: Vec<(PathBuf, Card)>,
    /// The documents of a root, when opening it had listed them. No walk is
    /// made to fill this.
    counted: Vec<(PathBuf, usize)>,
    /// The roots still to be read.
    queue: Vec<PathBuf>,
    reading: bool,
    /// The rows that the filter lets through, as they are shown.
    rows: Vec<Row>,
    /// The tile chosen by hand; the first one shown stands in for it.
    picked: Option<PathBuf>,
    /// The tile whose menu is open.
    menu: Option<PathBuf>,
}

impl Recents {
    pub(super) fn kept(file: Option<PathBuf>) -> Self {
        Self {
            file,
            ..Self::default()
        }
    }

    pub const fn list(&self) -> Option<&List> {
        self.list.as_ref()
    }

    pub const fn refused(&self) -> Option<Refused> {
        self.refused
    }

    /// Whether the rows wait for a write before another change.
    pub const fn writing(&self) -> bool {
        self.writing
    }

    /// Whether there is a state folder to keep the list in.
    pub const fn is_kept(&self) -> bool {
        self.file.is_some()
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The tile that Open opens: always one of those shown.
    pub fn selected(&self) -> Option<&Row> {
        let mut rows = self.rows.iter();
        let picked = rows.find(|row| self.picked.as_deref() == Some(row.root()));
        picked.or_else(|| self.rows.first())
    }

    pub fn menu(&self) -> Option<&Path> {
        self.menu.as_deref()
    }

    pub(super) fn pick(&mut self, root: PathBuf) {
        self.picked = Some(root);
    }

    /// The tile of the menu that opens is the chosen one.
    pub(super) fn open_menu(&mut self, root: Option<PathBuf>) {
        if let Some(root) = &root {
            self.picked = Some(root.clone());
        }
        self.menu = root;
    }

    /// Whether there was a menu to close.
    pub(super) fn close_menu(&mut self) -> bool {
        self.menu.take().is_some()
    }

    /// The intent to write now. One that arrives during a write waits for it if
    /// it is an opening; only the latest is kept. Changes of rows are refused.
    fn begin(&mut self, intent: Intent) -> Option<Intent> {
        if let Intent::Touch { root, .. } | Intent::Relocate { to: root, .. } = &intent {
            // The folder was just looked at: its card is read anew.
            self.cards.retain(|(held, _)| held != root);
        }
        if !self.writing {
            self.writing = true;
            return Some(intent);
        }
        if matches!(intent, Intent::Touch { .. } | Intent::Relocate { .. }) {
            self.waiting = Some(intent);
        }
        None
    }

    /// The write is over: the intent that waited for it, now the one written.
    fn done(&mut self) -> Option<Intent> {
        let next = self.waiting.take();
        self.writing = next.is_some();
        next
    }

    fn take(&mut self, list: List) {
        self.list = Some(list);
        self.refused = None;
        self.queue_unread();
        self.rebuild();
    }

    fn card_of(&self, root: &Path) -> Option<&Card> {
        let mut cards = self.cards.iter();
        cards.find(|(held, _)| held == root).map(|(_, card)| card)
    }

    fn roots(&self) -> impl Iterator<Item = &Path> {
        let entries = self.list.iter().flat_map(List::shown);
        entries.map(recent_projects::Entry::root)
    }

    /// Queue the roots without a card and drop the cards without a row.
    fn queue_unread(&mut self) {
        let mut cards = std::mem::take(&mut self.cards);
        cards.retain(|(root, _)| self.roots().any(|held| held == root));
        self.cards = cards;
        let unread = self.roots().filter(|root| self.card_of(root).is_none());
        self.queue = unread.map(Path::to_path_buf).collect();
    }

    /// Read every card again, keeping what is shown until it arrives.
    fn refresh(&mut self) {
        self.queue = self.roots().map(Path::to_path_buf).collect();
        self.rebuild();
    }

    /// The next root to read, those of the rows in sight first.
    fn next(&mut self) -> Option<PathBuf> {
        if self.reading {
            return None;
        }
        let mut visible = self.rows.iter().map(Row::root);
        let sought = visible.find_map(|root| self.queue.iter().position(|held| held == root));
        let index = sought.or_else(|| (!self.queue.is_empty()).then_some(0))?;
        self.reading = true;
        Some(self.queue.remove(index))
    }

    /// Take the card read for `root`, whose row may be gone by now.
    fn read(&mut self, root: PathBuf, card: Card) {
        self.reading = false;
        if !self.roots().any(|held| held == root) {
            return;
        }
        self.cards.retain(|(held, _)| *held != root);
        self.cards.push((root, card));
        self.rebuild();
    }

    fn narrow(&mut self, filter: String) {
        self.filter = filter;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let needle = self.filter.trim().to_lowercase();
        let now = now();
        let entries = self.list.iter().flat_map(List::shown);
        let rows = entries.map(|entry| {
            let root = entry.root();
            let mut counted = self.counted.iter();
            let documents = counted.find(|(held, _)| held == root);
            let documents = documents.map(|(_, count)| *count);
            Row::new(entry, self.card_of(root), documents, now)
        });
        self.rows = rows.filter(|row| row.answers(&needle)).collect();
    }

    /// What the opening of `root` knew of its documents, in place of what an
    /// earlier one did.
    pub(super) fn count(&mut self, root: &Path, documents: Option<usize>) {
        self.counted.retain(|(held, _)| held != root);
        let counted = documents.map(|count| (root.to_path_buf(), count));
        self.counted.extend(counted);
        self.rebuild();
    }
}

/// Whether two roots of the list are one folder.
fn same_folder(first: &Path, second: &Path) -> bool {
    let held = Folder::of(first);
    held.is_some_and(|held| Folder::of(second).is_some_and(|other| held.is_at(other.path())))
}

impl Studio {
    pub(in crate::studio) fn load_projects(&mut self) -> Task<Message> {
        let Some(file) = self.hub.recents.file.clone() else {
            return Task::none();
        };
        let lost = Msg::Projects(Err(Refused::Read(StoreError::Interrupted)));
        self.background(Action::Hub(lost), move || {
            Action::Hub(Msg::Projects(recent_projects::read(&file)))
        })
    }

    pub(super) fn projects_read(&mut self, read: Result<List, Refused>) -> Task<Message> {
        match read {
            // A project opened meanwhile has already written a newer one, and
            // then neither what was read nor why it was not counts.
            _ if self.hub.recents.list.is_some() => {}
            Ok(list) => self.hub.recents.take(list),
            Err(why) => {
                self.status = why.message();
                self.hub.recents.refused = Some(why);
            }
        }
        self.read_next_card()
    }

    /// Put the project that was entered first in the recent ones.
    pub(super) fn note_opening(
        &mut self,
        root: PathBuf,
        replacing: Option<&Path>,
    ) -> Task<Message> {
        let at = now();
        let intent = match replacing {
            Some(from) => Intent::Relocate {
                from: from.to_path_buf(),
                to: root,
                at,
            },
            None => Intent::Touch { root, at },
        };
        self.change_projects(intent)
    }

    pub(super) fn pin_project(&mut self, root: PathBuf, pinned: bool) -> Task<Message> {
        self.change_row(Intent::SetPinned { root, pinned })
    }

    /// Take a project out of the history. Nothing else of it changes.
    pub(super) fn forget_project(&mut self, root: PathBuf) -> Task<Message> {
        let offered = self
            .startup_project()
            .is_some_and(|held| held == root || same_folder(held, &root));
        if offered && !self.hub.recents.writing {
            self.status = if self.prefs.reopen_last_project {
                REOPENED
            } else {
                OFFERED
            };
        }
        self.change_row(Intent::Remove { root })
    }

    fn change_row(&mut self, intent: Intent) -> Task<Message> {
        if self.hub.recents.writing {
            self.status = SAVING;
            return Task::none();
        }
        self.change_projects(intent)
    }

    fn change_projects(&mut self, intent: Intent) -> Task<Message> {
        let Some(file) = self.hub.recents.file.clone() else {
            return Task::none();
        };
        match self.hub.recents.begin(intent) {
            Some(intent) => self.write_projects(file, intent),
            None => Task::none(),
        }
    }

    fn write_projects(&mut self, file: PathBuf, intent: Intent) -> Task<Message> {
        let lost = Msg::Noted(Err(Refused::Write(StoreError::Interrupted)));
        self.background(Action::Hub(lost), move || {
            Action::Hub(Msg::Noted(recent_projects::update(
                &file,
                &intent,
                same_folder,
            )))
        })
    }

    pub(super) fn projects_written(&mut self, written: Result<Stored, Refused>) -> Task<Message> {
        match written {
            Ok(stored) => {
                if stored.full {
                    self.status = recent_projects::FULL;
                } else if let Some(warning) = stored.warning {
                    self.status = warning.message();
                }
                self.hub.recents.take(stored.list);
            }
            Err(why) => {
                self.status = why.message();
                if why.resettable() {
                    self.hub.recents.refused = Some(why);
                }
            }
        }
        let waited = self.write_waiting();
        Task::batch([waited, self.read_next_card()])
    }

    fn write_waiting(&mut self) -> Task<Message> {
        let next = self.hub.recents.done();
        match (next, self.hub.recents.file.clone()) {
            (Some(intent), Some(file)) => self.write_projects(file, intent),
            _ => Task::none(),
        }
    }

    /// Put an empty list over one that cannot be used, as the user asked.
    pub(super) fn reset_projects(&mut self) -> Task<Message> {
        let recents = &mut self.hub.recents;
        let usable = recents.refused.is_none_or(|why| !why.resettable());
        if recents.writing || usable {
            return Task::none();
        }
        let Some(file) = recents.file.clone() else {
            return Task::none();
        };
        recents.writing = true;
        let lost = Msg::ListReset(Err(Refused::Write(StoreError::Interrupted)));
        self.background(Action::Hub(lost), move || {
            Action::Hub(Msg::ListReset(recent_projects::reset(&file)))
        })
    }

    pub(super) fn projects_reset(
        &mut self,
        reset: Result<Option<Warning>, Refused>,
    ) -> Task<Message> {
        match reset {
            Ok(warning) => {
                self.status = warning.map_or(RESET, Warning::message);
                self.hub.recents.take(List::default());
            }
            Err(why) => self.status = why.message(),
        }
        self.write_waiting()
    }

    pub(super) fn filter_projects(&mut self, filter: String) {
        self.hub.recents.narrow(filter);
    }

    /// The hub came forward: the cards are read again.
    pub(super) fn refresh_cards(&mut self) -> Task<Message> {
        self.hub.recents.refresh();
        self.read_next_card()
    }

    pub(super) fn card_read(&mut self, root: PathBuf, card: Card) -> Task<Message> {
        self.hub.recents.read(root, card);
        self.read_next_card()
    }

    /// Read one card, when the hub is in front and none is being read.
    fn read_next_card(&mut self) -> Task<Message> {
        if self.hub.screen == Screen::Workspace {
            return Task::none();
        }
        let Some(root) = self.hub.recents.next() else {
            return Task::none();
        };
        let lost = Msg::Examined(root.clone(), Card::default());
        self.background(Action::Hub(lost), move || {
            let card = cards::examine(&root);
            Action::Hub(Msg::Examined(root, card))
        })
    }
}
