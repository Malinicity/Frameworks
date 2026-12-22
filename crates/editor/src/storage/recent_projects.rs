//! The projects this person used, in their state folder: where each one is,
//! when it was last used and whether it is pinned. Changing the list never
//! touches a project.

use super::{Base, Disk, Expect, Fs as _, StoreError, Warning, disk, observe, publish_state};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

const KIND: &str = "frameworks-recent-projects ";
const HEAD: &str = "frameworks-recent-projects 1";
const MAX_BYTES: usize = 256 * 1024;
pub const MAX_ENTRIES: usize = 24;
/// What to say when [`Stored::full`].
pub const FULL: &str = "Every recent project is pinned · this one was not added to the list";

/// Where the list is kept, when there is a state folder.
pub fn file() -> Option<PathBuf> {
    Some(super::preferences::file()?.with_file_name("recent-projects.txt"))
}

/// One project. Its root is also what identifies its row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    root: PathBuf,
    used: u64,
    pinned: bool,
}

impl Entry {
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Seconds since the Unix epoch.
    pub const fn used(&self) -> u64 {
        self.used
    }

    pub const fn pinned(&self) -> bool {
        self.pinned
    }
}

/// The projects, the most recently used first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct List(Vec<Entry>);

/// What the user did. It says the result wanted, never "the other one", so it
/// means the same on a list that another editor changed meanwhile.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Intent {
    /// The project at `root` was opened.
    Touch {
        root: PathBuf,
        at: u64,
    },
    SetPinned {
        root: PathBuf,
        pinned: bool,
    },
    Remove {
        root: PathBuf,
    },
    /// The project listed at `from` was opened at `to`.
    Relocate {
        from: PathBuf,
        to: PathBuf,
        at: u64,
    },
}

/// Whether two roots are one place; only the caller can ask the filesystem.
type Same<'a> = dyn Fn(&Path, &Path) -> bool + 'a;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Applied {
    Changed,
    Kept,
    Full,
}

impl List {
    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// The order they are shown in: the pinned ones first.
    pub fn shown(&self) -> impl Iterator<Item = &Entry> {
        let held = |pinned| self.0.iter().filter(move |entry| entry.pinned == pinned);
        held(true).chain(held(false))
    }

    fn apply(&mut self, intent: &Intent, same: &Same<'_>) -> Result<Applied, Refused> {
        let names = |entry: &Entry, root: &Path| entry.root == root || same(&entry.root, root);
        let changed = match intent {
            Intent::Touch { root, at } => return self.use_at(&[root], root, *at, same),
            Intent::Relocate { from, to, at } => {
                return self.use_at(&[from, to], to, *at, same);
            }
            Intent::SetPinned { root, pinned } => {
                let mut changed = false;
                for entry in &mut self.0 {
                    if entry.pinned != *pinned && names(entry, root) {
                        entry.pinned = *pinned;
                        changed = true;
                    }
                }
                changed
            }
            Intent::Remove { root } => {
                let before = self.0.len();
                self.0.retain(|entry| !names(entry, root));
                self.0.len() != before
            }
        };
        Ok(if changed {
            Applied::Changed
        } else {
            Applied::Kept
        })
    }

    /// Put `root` first in place of every row naming one of `replaced`, pinned
    /// if any of them was. The oldest unpinned row makes room.
    fn use_at(
        &mut self,
        replaced: &[&Path],
        root: &Path,
        at: u64,
        same: &Same<'_>,
    ) -> Result<Applied, Refused> {
        if stored(root).is_none() {
            return Err(Refused::Path);
        }
        let before = self.0.clone();
        let mut pinned = false;
        self.0.retain(|entry| {
            let gone = replaced
                .iter()
                .any(|old| entry.root == *old || same(&entry.root, old));
            pinned |= gone && entry.pinned;
            !gone
        });
        let root = root.to_path_buf();
        self.0.insert(
            0,
            Entry {
                root,
                used: at,
                pinned,
            },
        );
        if self.0.len() > MAX_ENTRIES
            && let Some(oldest) = self.0.iter().rposition(|entry| !entry.pinned)
        {
            self.0.remove(oldest);
            if oldest == 0 {
                return Ok(Applied::Full);
            }
        }
        Ok(if self.0 == before {
            Applied::Kept
        } else {
            Applied::Changed
        })
    }
}

/// Why the list was not read or not changed. The file is as it was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    /// Another version wrote it.
    Version,
    Damaged,
    Read(StoreError),
    /// The project's path cannot be written faithfully as one field.
    Path,
    Write(StoreError),
    /// It changed again while the change was being applied a second time.
    Conflict,
}

impl Refused {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Version => "The recent projects list is of another version · it was kept",
            Self::Damaged => "The recent projects list is damaged · it was kept",
            Self::Read(StoreError::TooLarge) => {
                "The recent projects list exceeds 256 KiB · it was kept"
            }
            Self::Read(_) => "The recent projects list could not be read · it was kept",
            Self::Path => "This project's path cannot be stored · it was not added to the list",
            Self::Write(StoreError::TooLarge) => {
                "The recent projects list would exceed 256 KiB · it was not changed"
            }
            Self::Write(error) => error.message(),
            Self::Conflict => "Another editor changed the recent projects list · it was kept",
        }
    }

    /// Whether to offer [`reset`]: the file itself is what cannot be used.
    pub const fn resettable(self) -> bool {
        matches!(self, Self::Version | Self::Damaged | Self::Read(_))
    }
}

/// The list as it is after a change.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stored {
    pub list: List,
    /// The project was not added: every row is pinned.
    pub full: bool,
    /// The list was written, and something that followed went wrong.
    pub warning: Option<Warning>,
}

/// The text of one root, when it is one a row can hold.
fn stored(root: &Path) -> Option<&str> {
    root.to_str()
        .filter(|text| root.is_absolute() && !text.contains(char::is_control))
}

fn row(line: &str) -> Option<Entry> {
    let mut fields = line.splitn(3, '\t');
    let pinned = match fields.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let used = fields.next()?;
    if !used.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let used = used.parse().ok()?;
    let root = Path::new(fields.next()?);
    stored(root)?;
    Some(Entry {
        root: root.to_path_buf(),
        used,
        pinned,
    })
}

fn parse(bytes: &[u8]) -> Result<List, Refused> {
    if bytes.len() > MAX_BYTES {
        return Err(Refused::Read(StoreError::TooLarge));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Refused::Damaged)?;
    let mut lines = text.lines();
    match lines.next() {
        Some(HEAD) => {}
        Some(other) if other.starts_with(KIND) => return Err(Refused::Version),
        _ => return Err(Refused::Damaged),
    }
    // A row without its end may be a path cut short.
    if !text.ends_with('\n') {
        return Err(Refused::Damaged);
    }
    let entries = lines.map(row).collect::<Option<Vec<_>>>();
    entries
        .filter(|entries| entries.len() <= MAX_ENTRIES)
        .map(List)
        .ok_or(Refused::Damaged)
}

fn serialize(list: &List) -> Result<Vec<u8>, Refused> {
    let mut text = [HEAD, "\n"].concat();
    for entry in &list.0 {
        text.push_str(if entry.pinned { "1\t" } else { "0\t" });
        text.push_str(&entry.used.to_string());
        text.push('\t');
        text.push_str(stored(&entry.root).ok_or(Refused::Path)?);
        text.push('\n');
    }
    if text.len() > MAX_BYTES {
        return Err(Refused::Write(StoreError::TooLarge));
    }
    Ok(text.into_bytes())
}

/// The list and what a write over it must still find. No file is an empty list.
fn snapshot(file: &Path) -> Result<(List, Expect), Refused> {
    match Disk.read(file, MAX_BYTES) {
        Ok(bytes) => Ok((parse(&bytes)?, Expect::Matches(Base::of(&bytes)))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok((List::default(), Expect::Absent))
        }
        Err(error) => Err(Refused::Read(disk::classify(&error))),
    }
}

pub fn read(file: &Path) -> Result<List, Refused> {
    snapshot(file).map(|(list, _)| list)
}

fn replace(file: &Path, list: &List, expect: Expect) -> Result<Option<Warning>, Refused> {
    match publish_state(file, &serialize(list)?, expect) {
        Ok(published) => Ok(published.warning),
        Err(StoreError::Changed | StoreError::Exists) => Err(Refused::Conflict),
        Err(error) => Err(Refused::Write(error)),
    }
}

fn attempt(file: &Path, intent: &Intent, same: &Same<'_>) -> Result<Stored, Refused> {
    let (mut list, expect) = snapshot(file)?;
    let applied = list.apply(intent, same)?;
    let warning = match applied {
        Applied::Changed => replace(file, &list, expect)?,
        Applied::Kept | Applied::Full => None,
    };
    Ok(Stored {
        list,
        full: applied == Applied::Full,
        warning,
    })
}

/// Apply `intent` to the stored list. If the file changes between its reading
/// and its writing, it is read again and the intent applied once more.
pub fn update(
    file: &Path,
    intent: &Intent,
    same: impl Fn(&Path, &Path) -> bool,
) -> Result<Stored, Refused> {
    match attempt(file, intent, &same) {
        Err(Refused::Conflict) => attempt(file, intent, &same),
        done => done,
    }
}

/// Put an empty list over whatever is there. Only for a user who asked to.
pub fn reset(file: &Path) -> Result<Option<Warning>, Refused> {
    let expect = observe(&Disk, file).map_err(Refused::Read)?;
    replace(file, &List::default(), expect)
}
