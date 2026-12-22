//! The project manifest: the small file in a project's root that names the document to open.
//! Its syntax is checked apart from the disk, and only the editor reads what it says.

// The open coordinator that calls most of this comes after it; the expectation
// fails, and this goes, once all of it is used.
#![cfg_attr(not(test), expect(dead_code))]

use super::names::creatable;
use super::{Base, Disk, EXTENSION, Fs as _, StoreError, classify};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

pub(crate) const PROJECT_EXTENSION: &str = "fwks";
const HEAD: &str = "frameworks-project 1";
const LIMIT: usize = 64 * 1024;
const ENTRY: &str = "entry ";
/// The manifest of a project whose folder name cannot be one.
const PLAIN_NAME: &str = "project.fwks";
/// UTF-16 units NTFS allows in one name.
const LONGEST_NAME: usize = 255;

/// Why the content of a manifest is not one this editor reads or writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    TooLarge,
    NotUtf8,
    Header,
    Unsupported,
    Layout,
    Entry,
}

impl Problem {
    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::TooLarge => "The project file is too large to be one.",
            Self::NotUtf8 => "The project file is not readable text.",
            Self::Header => "This is not a Frameworks project file.",
            Self::Unsupported => {
                "The project file was made by a different version of Frameworks. It was left as it is."
            }
            Self::Layout => "The project file holds lines that do not belong in it.",
            Self::Entry => {
                "The startup document must be a Frameworks document inside the project folder."
            }
        }
    }
}

/// The startup document `bytes` name, or `None` for a project with no graphs.
pub(crate) fn parse(bytes: &[u8]) -> Result<Option<&str>, Problem> {
    if bytes.len() > LIMIT {
        return Err(Problem::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Problem::NotUtf8)?;
    let text = text.strip_prefix('\u{feff}').map_or(text, |rest| rest);
    let mut lines = text.lines();
    let header = lines.next().ok_or(Problem::Header)?;
    if header != HEAD {
        let version = header
            .strip_prefix("frameworks-project ")
            .ok_or(Problem::Header)?;
        return Err(
            if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()) {
                Problem::Unsupported
            } else {
                Problem::Header
            },
        );
    }
    let Some(line) = lines.next() else {
        return Ok(None);
    };
    if lines.next().is_some() {
        return Err(Problem::Layout);
    }
    let value = line.strip_prefix(ENTRY).ok_or(Problem::Layout)?;
    validate_entry(value)?;
    Ok(Some(value))
}

/// Whether `value` is a relative path of ordinary names, written with `/`, that
/// ends in a document.
pub(crate) fn validate_entry(value: &str) -> Result<(), Problem> {
    let document = Path::new(value)
        .extension()
        .is_some_and(|held| held.eq_ignore_ascii_case(EXTENSION));
    if document && value.split('/').all(creatable) {
        Ok(())
    } else {
        Err(Problem::Entry)
    }
}

/// The names of `path` joined with `/`, when it is made of ordinary names that
/// can be written without loss.
fn joined(path: &Path) -> Option<String> {
    let mut text = String::new();
    for part in path.components() {
        let Component::Normal(name) = part else {
            return None;
        };
        if !text.is_empty() {
            text.push('/');
        }
        text.push_str(name.to_str()?);
    }
    Some(text)
}

/// The canonical bytes of a manifest naming `entry`, a path relative to its project.
pub(crate) fn encode(entry: Option<&Path>) -> Result<Vec<u8>, Problem> {
    let value = match entry {
        Some(path) => {
            let value = joined(path).ok_or(Problem::Entry)?;
            validate_entry(&value)?;
            Some(value)
        }
        None => None,
    };
    let line = value
        .as_ref()
        .map_or(0, |value| ENTRY.len() + value.len() + 1);
    let length = HEAD.len() + 1 + line;
    if length > LIMIT {
        return Err(Problem::TooLarge);
    }
    let mut bytes = Vec::with_capacity(length);
    bytes.extend_from_slice(HEAD.as_bytes());
    bytes.push(b'\n');
    if let Some(value) = value {
        bytes.extend_from_slice(ENTRY.as_bytes());
        bytes.extend_from_slice(value.as_bytes());
        bytes.push(b'\n');
    }
    Ok(bytes)
}

/// A manifest as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Manifest {
    path: PathBuf,
    entry: Option<PathBuf>,
    base: Base,
}

impl Manifest {
    /// The resolved path of the file.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The startup document, relative to the project.
    pub(crate) fn entry(&self) -> Option<&Path> {
        self.entry.as_deref()
    }

    /// What the file held, for an edit that must still find it there.
    pub(crate) const fn base(&self) -> Base {
        self.base
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    /// The file could not be read. It may well be there and be sound.
    File(StoreError),
    /// The file was read and what it says is refused.
    Content(Problem),
}

/// Which manifest could not be taken, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    path: PathBuf,
    cause: Cause,
}

impl Failure {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) const fn cause(&self) -> Cause {
        self.cause
    }

    pub(crate) const fn message(&self) -> &'static str {
        match self.cause {
            Cause::File(error) => error.message(),
            Cause::Content(problem) => problem.message(),
        }
    }
}

/// Read the manifest at `path`, which must be an ordinary file and no link.
pub(crate) fn read(path: &Path) -> Result<Manifest, Failure> {
    let failed = |cause| Failure {
        path: path.to_path_buf(),
        cause,
    };
    let file = |error| failed(Cause::File(error));
    let (Some(root), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(file(StoreError::InvalidPath));
    };
    let resolved = contained(root, Path::new(name)).map_err(file)?;
    let bytes = Disk
        .read(&resolved, LIMIT + 1)
        .map_err(|error| file(classify(&error)))?;
    let entry = parse(&bytes).map_err(|problem| failed(Cause::Content(problem)))?;
    Ok(Manifest {
        entry: entry.map(|value| value.split('/').collect()),
        base: Base::of(&bytes),
        path: resolved,
    })
}

/// Why an entry that takes the manifest's suffix cannot be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Irregular {
    Link,
    Folder,
    Special,
    /// Nothing stands before the suffix.
    Unnamed,
}

impl Irregular {
    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::Link => "It is a link or junction, not a file of this folder.",
            Self::Folder => "It is a folder, not a file.",
            Self::Special => "It is not an ordinary file.",
            Self::Unnamed => "It has no name before .fwks.",
        }
    }
}

/// An entry of a project's root that claims to be its manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    path: PathBuf,
    irregular: Option<Irregular>,
}

impl Candidate {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) const fn irregular(&self) -> Option<Irregular> {
        self.irregular
    }
}

/// Whether the name `path` ends in takes the suffix kept for manifests, in any case.
pub(crate) fn takes_suffix(path: &[u8]) -> bool {
    let suffix = PROJECT_EXTENSION.len() + 1;
    path.len()
        .checked_sub(suffix)
        .and_then(|start| path.get(start..))
        .and_then(<[u8]>::split_first)
        .is_some_and(|(dot, rest)| {
            *dot == b'.' && rest.eq_ignore_ascii_case(PROJECT_EXTENSION.as_bytes())
        })
}

#[cfg(windows)]
fn redirected(found: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    const REPARSE: u32 = 0x400;
    found.file_attributes() & REPARSE != 0 || found.file_type().is_symlink()
}

#[cfg(not(windows))]
fn redirected(found: &fs::Metadata) -> bool {
    found.file_type().is_symlink()
}

fn irregular(name: &[u8], found: &fs::Metadata) -> Option<Irregular> {
    if redirected(found) {
        Some(Irregular::Link)
    } else if found.is_dir() {
        Some(Irregular::Folder)
    } else if !found.is_file() {
        Some(Irregular::Special)
    } else if name.len() == PROJECT_EXTENSION.len() + 1 {
        Some(Irregular::Unnamed)
    } else {
        None
    }
}

/// Every direct child of `root` that takes the suffix, hidden or not, sorted by
/// name. One entry that cannot be looked at fails the whole list: it could be
/// the second manifest.
pub(crate) fn candidates(root: &Path) -> Result<Vec<Candidate>, StoreError> {
    let failed = |error: io::Error| classify(&error);
    let mut found = Vec::new();
    for entry in fs::read_dir(root).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name();
        if !takes_suffix(name.as_encoded_bytes()) {
            continue;
        }
        // The metadata of the entry itself: a link is not followed.
        let metadata = entry.metadata().map_err(failed)?;
        found.push(Candidate {
            path: entry.path(),
            irregular: irregular(name.as_encoded_bytes(), &metadata),
        });
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// The name of the manifest of a new project.
pub(crate) fn new_name(project_name: &str) -> Result<String, StoreError> {
    // The suffix is added to the whole name, dots included.
    let name = [project_name, ".", PROJECT_EXTENSION].concat();
    if creatable(project_name) && name.encode_utf16().count() <= LONGEST_NAME {
        Ok(name)
    } else {
        Err(StoreError::InvalidPath)
    }
}

/// The name of the manifest of a project that already has a folder.
pub(crate) fn folder_name(root: &Path) -> String {
    let derived = root.file_name().and_then(|name| name.to_str());
    match derived.map(new_name) {
        Some(Ok(name)) => name,
        Some(Err(_)) | None => String::from(PLAIN_NAME),
    }
}

/// Where `relative` is under the real folder of `root`, when it is made of
/// ordinary names and no link or junction stands anywhere on the way. It need
/// not exist; what does exist before its last name is a folder, and at it a file.
pub(crate) fn contained(root: &Path, relative: &Path) -> Result<PathBuf, StoreError> {
    let relative = joined(relative)
        .filter(|text| text.split('/').all(creatable))
        .ok_or(StoreError::InvalidPath)?;
    let root = Disk.resolve(root)?;
    builder::contained(&root, &relative).map_err(|error| match error.kind() {
        // What the walk refuses itself: a link or the wrong kind of entry.
        io::ErrorKind::Other => StoreError::Moved,
        _ => classify(&error),
    })
}

#[cfg(test)]
mod tests;
