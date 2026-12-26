//! A row of the recent projects as it is shown. It is made when the list, a
//! card or the filter changes, so that drawing it reads and sorts nothing.

use super::cards::{Card, Place};
use crate::storage::recent_projects::Entry;
use std::path::{Path, PathBuf};

const DAY: u64 = 86_400;
const CHECKING: &str = "Checking…";

/// The age of a use at `used`, seen at `now`, by days of UTC. Both are seconds
/// since the Unix epoch.
pub fn age(used: u64, now: u64) -> String {
    let Some(days) = (now / DAY).checked_sub(used / DAY) else {
        return String::from("Unknown date");
    };
    match days {
        0 => String::from("Today"),
        1 => String::from("Yesterday"),
        days => [&days.to_string(), " days ago"].concat(),
    }
}

/// The names that tell the buttons of one row from those of a homonym.
#[derive(Debug)]
pub struct Names {
    pub select: String,
    pub more: String,
    pub open: String,
    pub pin: String,
    pub remove: String,
    pub locate: String,
}

#[derive(Debug)]
pub struct Row {
    root: PathBuf,
    title: String,
    /// The letter that stands for the project on its tile.
    initial: String,
    path: String,
    details: String,
    /// What the path leads to, once it was looked at.
    place: Option<Place>,
    pinned: bool,
    names: Names,
}

impl Row {
    pub(super) fn new(
        entry: &Entry,
        card: Option<&Card>,
        documents: Option<usize>,
        now: u64,
    ) -> Self {
        let root = entry.root();
        let path = crate::storage::display(root);
        let title = match card.and_then(Card::name) {
            Some(name) => String::from(name),
            None => folder_name(root),
        };
        let version = match card {
            None => String::from(CHECKING),
            Some(card) => card.version().map_or_else(
                || String::from("Unknown version"),
                |version| ["Godot ", version].concat(),
            ),
        };
        let mut details = version;
        if let Some(manifest) = card.and_then(Card::manifest) {
            details.push_str(" · ");
            details.push_str(manifest);
        }
        if let Some(count) = documents {
            details.push_str(" · ");
            details.push_str(&count.to_string());
            details.push_str(if count == 1 {
                " document"
            } else {
                " documents"
            });
        }
        details.push_str(" · ");
        details.push_str(&age(entry.used(), now));
        let pinned = entry.pinned();
        let named = |verb: &str| [verb, " ", &title, " at ", &path].concat();
        let names = Names {
            select: named("Select"),
            more: named("More actions for"),
            open: named("Open"),
            pin: named(if pinned { "Unpin" } else { "Pin" }),
            remove: named("Remove"),
            locate: named("Locate"),
        };
        Self {
            root: root.to_path_buf(),
            place: card.map(Card::place),
            initial: title.chars().take(1).flat_map(char::to_uppercase).collect(),
            title,
            path,
            details,
            pinned,
            names,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn initial(&self) -> &str {
        &self.initial
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn details(&self) -> &str {
        &self.details
    }

    pub const fn place(&self) -> Option<Place> {
        self.place
    }

    /// What is known of the path, in words.
    pub const fn state(&self) -> &'static str {
        match self.place {
            None => CHECKING,
            Some(Place::Folder) => "Available",
            Some(Place::Missing) => "Missing",
            Some(Place::Denied) => "Access denied",
            Some(Place::Unknown) => "Unknown",
        }
    }

    pub const fn missing(&self) -> bool {
        matches!(self.place, Some(Place::Missing))
    }

    pub const fn pinned(&self) -> bool {
        self.pinned
    }

    pub const fn names(&self) -> &Names {
        &self.names
    }

    /// Whether the name or the path holds `needle`, which is in lower case.
    pub(super) fn answers(&self, needle: &str) -> bool {
        needle.is_empty()
            || self.title.to_lowercase().contains(needle)
            || self.path.to_lowercase().contains(needle)
    }
}

fn folder_name(root: &Path) -> String {
    root.file_name().map_or_else(
        || crate::storage::display(root),
        |name| name.to_string_lossy().into_owned(),
    )
}
