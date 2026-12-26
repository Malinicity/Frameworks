//! Filesystem adapter for authoring documents and recovery drafts.

mod alias;
mod disk;
pub mod draft;
mod held;
pub mod journal;
pub(crate) mod manifest;
pub mod migration;
mod names;
pub mod preferences;
pub mod recent;
pub mod recent_projects;
pub mod resource_tools;
pub mod shortcuts;
#[cfg(test)]
pub(crate) mod tests;

pub use alias::{Alias, compare as compare_files};
pub use disk::{
    Disk, Failed, Fs, Published, Warning, admit_format, classify, load, observe, publish,
};
pub(crate) use names::creatable;
// A test elsewhere implements [`Fs`], which names it.
#[cfg(test)]
pub(crate) use disk::Held;

use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use visual::document::{DocumentData, FormatError};

pub const EXTENSION: &str = "fwdoc";

/// Content identity of a file as last read or written by this editor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Base {
    pub length: u64,
    pub hash: u64,
}

impl Base {
    pub fn of(bytes: &[u8]) -> Self {
        // FNV-1a: a stable, dependency-free content fingerprint.
        let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        Self {
            length: bytes.len() as u64,
            hash,
        }
    }
}

/// What the destination must contain for a publication to be admitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Expect {
    Absent,
    /// The content the user saw or last wrote, and nothing else.
    Matches(Base),
    /// A file whose name belongs to this process, such as its recovery draft.
    /// Never used for a document.
    Owned,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoreError {
    NotFound,
    Denied,
    Busy,
    DiskFull,
    Io,
    NotText,
    TooLarge,
    Exists,
    Changed,
    Unverified,
    InvalidPath,
    Damaged,
    /// The destination resolves elsewhere than when it was authorized.
    Moved,
    /// The volume cannot give a file a name without risking another file.
    Unsupported,
    /// The worker ended without reporting whether it finished.
    Interrupted,
    /// Replacing this file would move it to a format older editors cannot read.
    OlderFormat,
    Format(FormatError),
}

impl StoreError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotFound => "The file or folder does not exist.",
            Self::Denied => "Access was denied. Check the permissions or choose another location.",
            Self::Busy => "Another program is using the file. Close it there and retry.",
            Self::DiskFull => "There is not enough disk space. The previous file was kept.",
            Self::Io => "The file operation failed. The previous file was kept.",
            Self::NotText => "The file is not UTF-8 text, so it is not a Frameworks document.",
            Self::TooLarge => "The file exceeds the 32 MiB document limit.",
            Self::Exists => "A file with that name already exists.",
            Self::Changed => "The file was changed by another program since it was opened.",
            Self::Unverified => {
                "The written data could not be verified. The previous file was kept."
            }
            Self::InvalidPath => "Enter a valid file name.",
            Self::Damaged => "The recovery draft is damaged.",
            Self::Moved => "That location now leads somewhere else. Choose it again.",
            Self::Unsupported => {
                "This drive cannot create a new file safely. Save to an NTFS or ReFS drive."
            }
            Self::Interrupted => {
                "The file operation stopped without reporting a result. Check the file and retry."
            }
            Self::OlderFormat => "Saving would update the file to a newer format.",
            Self::Format(error) => error.problem.message(),
        }
    }

    /// Which connection of a rejected document is wrong and how, formatted for
    /// whoever shows the refusal.
    pub fn told(self) -> Option<String> {
        match self {
            Self::Format(error) => error.told(),
            _ => None,
        }
    }

    /// The refusal in one line: a connection is named with its reason, which
    /// is then not said twice.
    pub fn said(self) -> String {
        match self.told() {
            Some(told) => told,
            None => String::from(self.message()),
        }
    }

    /// One-based line of a rejected document, when the failure has one.
    pub const fn line(self) -> Option<usize> {
        match self {
            Self::Format(error) if error.line > 0 => Some(error.line),
            _ => None,
        }
    }
}

/// A fully read and parsed file, detached from the workspace.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub path: PathBuf,
    pub base: Base,
    pub document: Box<DocumentData>,
}

/// Publish a file of the user's state folder, which is made first, at where its
/// name leads.
fn publish_state(file: &Path, bytes: &[u8], expect: Expect) -> Result<Published, StoreError> {
    let folder = file.parent().ok_or(StoreError::InvalidPath)?;
    std::fs::create_dir_all(folder).map_err(|error| classify(&error))?;
    publish(&Disk, &resolve(file)?, bytes, expect).map_err(|failed| failed.error)
}

/// Unpredictable value from the standard library's randomly keyed hasher.
pub fn nonce() -> u64 {
    RandomState::new().hash_one(std::time::SystemTime::now())
}

pub fn new_identity() -> visual::document::DocumentId {
    visual::document::DocumentId::new((u128::from(nonce()) << 64) | u128::from(nonce()))
}

/// Resolve links, junctions and on-disk case. A file that does not exist yet
/// is resolved through its parent folder.
pub fn resolve(path: &Path) -> Result<PathBuf, StoreError> {
    match std::fs::canonicalize(path) {
        Ok(resolved) => Ok(resolved),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let name = path.file_name().ok_or(StoreError::InvalidPath)?;
            let parent = path.parent().ok_or(StoreError::InvalidPath)?;
            let parent = std::fs::canonicalize(parent).map_err(|error| disk::classify(&error))?;
            Ok(parent.join(name))
        }
        Err(error) => Err(disk::classify(&error)),
    }
}

/// Path text for people, without the Windows verbatim prefix.
pub fn display(path: &Path) -> String {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) if !plain.starts_with("UNC") => plain.to_owned(),
        _ => text.into_owned(),
    }
}
