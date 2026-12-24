//! What a session of the interface may do, and where: one project, the
//! permissions it was given, and limits on what it moves.

use super::contract::{Code, Refusal};
use crate::storage::{self, StoreError, manifest};
use crate::studio::Folder;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Each is given on its own: none includes another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Permission {
    Read,
    Edit,
    Compile,
    WriteArtifact,
    /// Running code of the project, which also needs its trust grant.
    Execute,
    /// Writing a game made of the project.
    Export,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Permissions(u8);

impl Permissions {
    pub(crate) fn of(given: &[Permission]) -> Self {
        Self(given.iter().fold(0, |held, one| held | (1 << *one as u8)))
    }

    const fn allows(self, asked: Permission) -> bool {
        self.0 & (1 << asked as u8) != 0
    }
}

/// How much one session moves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Limits {
    /// Bytes of a request.
    pub(crate) request: usize,
    /// Bytes of an answer.
    pub(crate) response: usize,
    /// Bytes of one document.
    pub(crate) document: u64,
    /// Documents of one answer.
    pub(crate) documents: usize,
    /// Items of one page of a list.
    pub(crate) items: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            request: 1 << 20,
            response: 8 << 20,
            document: visual::document::MAX_BYTES as u64,
            documents: 4096,
            items: 500,
        }
    }
}

/// What engine and Cargo work is done with, as the command line stated it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Toolchain {
    pub(crate) godot: Option<PathBuf>,
    /// `--trust`: of this invocation alone and never written anywhere.
    pub(crate) trust: bool,
    /// Where the stored grants are read.
    pub(crate) preferences: Option<PathBuf>,
    /// Set to stop the work; what was started is killed.
    pub(crate) cancel: Arc<AtomicBool>,
    /// A test builds in a folder of its own, not in that of the editor.
    #[cfg(test)]
    pub(crate) state: Option<PathBuf>,
}

/// Folders of a project that no edit of it writes into, besides hidden ones.
const PROTECTED: [&str; 1] = ["frameworks_generated"];
/// The same, only where the project keeps them: what others made.
const PROTECTED_AT_ROOT: [&str; 2] = ["addons", "frameworks"];

/// One project, as a session was authorized to work on it.
#[derive(Debug)]
pub(crate) struct Workspace {
    folder: Folder,
    permissions: Permissions,
    limits: Limits,
    toolchain: Toolchain,
}

fn outside(relative: &str) -> Refusal {
    let message = [relative, " is not a path inside the project"].concat();
    Refusal::new(Code::OutsideProject, message)
}

impl Workspace {
    pub(crate) fn open(root: &Path, permissions: Permissions) -> Result<Self, Refusal> {
        let folder = Folder::of(root).filter(|folder| folder.path().is_dir());
        let folder = folder
            .ok_or_else(|| Refusal::new(Code::NotFound, "The project folder cannot be read"))?;
        if !folder.path().join("project.godot").is_file() {
            let why = "The folder holds no Godot project";
            return Err(Refusal::new(Code::NotAProject, why));
        }
        Ok(Self {
            folder,
            permissions,
            limits: Limits::default(),
            toolchain: Toolchain::default(),
        })
    }

    /// The same session, able to build with `toolchain`.
    pub(crate) fn with(self, toolchain: Toolchain) -> Self {
        Self { toolchain, ..self }
    }

    pub(crate) const fn toolchain(&self) -> &Toolchain {
        &self.toolchain
    }

    /// The same session for one more request, which `cancel` stops on its own.
    pub(crate) fn stopped_by(&self, cancel: Arc<AtomicBool>) -> Self {
        let toolchain = Toolchain {
            cancel,
            ..self.toolchain.clone()
        };
        Self {
            folder: self.folder.clone(),
            toolchain,
            ..*self
        }
    }

    #[cfg(test)]
    pub(crate) fn limited(self, limits: Limits) -> Self {
        Self { limits, ..self }
    }

    pub(crate) const fn limits(&self) -> Limits {
        self.limits
    }

    pub(crate) const fn folder(&self) -> &Folder {
        &self.folder
    }

    /// Refuse what the session was not given.
    pub(crate) fn require(&self, asked: Permission) -> Result<(), Refusal> {
        if self.permissions.allows(asked) {
            return Ok(());
        }
        let message = "The session was not given the permission this takes";
        Err(Refusal::new(Code::PermissionDenied, message))
    }

    /// Where `relative` is in the project: ordinary names only, and no link or
    /// junction on the way. It need not exist.
    pub(crate) fn locate(&self, relative: &str) -> Result<PathBuf, Refusal> {
        manifest::contained(self.folder.path(), Path::new(relative)).map_err(|error| match error {
            StoreError::InvalidPath | StoreError::Moved => outside(relative),
            StoreError::NotFound => Refusal::new(Code::NotFound, error.message()),
            other => Refusal::new(Code::Unreadable, other.message()),
        })
    }

    /// The same, for a file that an edit is going to write.
    pub(crate) fn locate_for_edit(&self, relative: &str) -> Result<PathBuf, Refusal> {
        self.require(Permission::Edit)?;
        self.locate_for_writing(relative)
    }

    /// The same, for a file that the session is going to write by whatever
    /// permission: not in a folder that is left alone.
    pub(crate) fn locate_for_writing(&self, relative: &str) -> Result<PathBuf, Refusal> {
        let path = self.locate(relative)?;
        // Also under the names the disk has, which a short name is not.
        let there = path
            .ancestors()
            .find_map(|held| storage::resolve(held).ok());
        let there = there.ok_or_else(|| outside(relative))?;
        let inside = there.strip_prefix(self.folder.path());
        let inside = inside.map_err(|_| outside(relative))?;
        if protected(Path::new(relative)) || protected(inside) {
            let message = [relative, " is in a folder that edits leave alone"].concat();
            return Err(Refusal::new(Code::Protected, message));
        }
        Ok(path)
    }
}

fn protected(relative: &Path) -> bool {
    let named = |held: &[&str], name: &str| held.iter().any(|one| name.eq_ignore_ascii_case(one));
    let mut names = relative.components().filter_map(|part| match part {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    let Some(first) = names.next() else {
        return false;
    };
    named(&PROTECTED_AT_ROOT, first)
        || std::iter::once(first)
            .chain(names)
            .any(|name| name.starts_with('.') || named(&PROTECTED, name))
}
