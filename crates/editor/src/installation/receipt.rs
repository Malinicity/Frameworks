//! `installed.txt`: one line for each thing this installer put on the machine.
//! It is written before the thing is made, so that a failed or cancelled step
//! leaves nothing unnamed, and the uninstaller removes only what it lists.

use super::payload::contained;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const NAME: &str = "installed.txt";
const PART: &str = "installed.txt.part";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Item {
    /// rustup, with all of its two folders, neither of which was there.
    Rustup,
    /// The pinned toolchain.
    Toolchain,
    /// A file or folder rustup added beside what was already there.
    Added(PathBuf),
    /// A file of the installation folder, from it.
    File(String),
    /// The command of a terminal.
    Link(PathBuf),
    /// A desktop entry or icon.
    Entry(PathBuf),
}

impl Item {
    fn line(&self) -> Option<String> {
        let held = |kind: &str, path: &Path| Some([kind, " ", path.to_str()?].concat());
        match self {
            Self::Rustup => Some(String::from("rustup")),
            Self::Toolchain => Some(String::from("toolchain")),
            Self::Added(path) => held("added", path),
            Self::File(path) => Some(["file ", path].concat()),
            Self::Link(path) => held("link", path),
            Self::Entry(path) => held("entry", path),
        }
    }

    /// A line that names nothing this can safely remove is no item.
    fn parse(line: &str) -> Option<Self> {
        match line {
            "rustup" => return Some(Self::Rustup),
            "toolchain" => return Some(Self::Toolchain),
            _ => {}
        }
        let (kind, held) = line.split_once(' ')?;
        if kind == "file" {
            return contained(held).then(|| Self::File(held.to_owned()));
        }
        let path = PathBuf::from(held);
        let whole = held.strip_prefix('/').is_some_and(contained);
        let item = match kind {
            "added" => Self::Added(path),
            "link" => Self::Link(path),
            "entry" => Self::Entry(path),
            _ => return None,
        };
        whole.then_some(item)
    }
}

#[derive(Debug)]
pub(super) struct Receipt {
    folder: PathBuf,
    items: Vec<Item>,
}

impl Receipt {
    pub(super) fn is_in(folder: &Path) -> bool {
        fs::symlink_metadata(folder.join(NAME)).is_ok_and(|held| held.is_file())
    }

    /// The receipt of the installation in `folder`, empty when it has none.
    pub(super) fn read(folder: &Path) -> io::Result<Self> {
        let text = if Self::is_in(folder) {
            fs::read_to_string(folder.join(NAME))?
        } else {
            String::new()
        };
        Ok(Self {
            folder: folder.to_path_buf(),
            items: text.lines().filter_map(Item::parse).collect(),
        })
    }

    pub(super) fn items(&self) -> &[Item] {
        &self.items
    }

    pub(super) fn has(&self, item: &Item) -> bool {
        self.items.contains(item)
    }

    pub(super) fn note(&mut self, item: Item) -> io::Result<()> {
        if self.has(&item) {
            return Ok(());
        }
        if item.line().and_then(|line| Item::parse(&line)).as_ref() != Some(&item) {
            let why = "a path that the receipt cannot hold";
            return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        }
        self.items.push(item);
        self.save()
    }

    pub(super) fn forget(&mut self, item: &Item) -> io::Result<()> {
        self.items.retain(|held| held != item);
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        let mut text = String::new();
        for line in self.items.iter().filter_map(Item::line) {
            text.extend([line.as_str(), "\n"]);
        }
        let part = self.folder.join(PART);
        fs::write(&part, text)?;
        fs::rename(part, self.folder.join(NAME))
    }

    /// Remove the receipt itself, once nothing of it is left to remove.
    pub(super) fn discard(self) -> io::Result<()> {
        for name in [PART, NAME] {
            match fs::remove_file(self.folder.join(name)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }
}
