//! Identity of the project selected before starting Cargo.
use crate::paths;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Id = (u64, u64);

#[cfg(windows)]
fn identity(file: &File) -> io::Result<Id> {
    let info = winapi_util::file::information(file)?;
    Ok((info.volume_serial_number(), info.file_index()))
}

#[cfg(unix)]
fn identity(file: &File) -> io::Result<Id> {
    use std::os::unix::fs::MetadataExt;
    let info = file.metadata()?;
    Ok((info.dev(), info.ino()))
}

fn open(path: &Path, directory: bool) -> io::Result<File> {
    paths::ordinary(path, directory)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const READ: u32 = 1;
        const WRITE: u32 = 2;
        if directory {
            options
                .custom_flags(BACKUP_SEMANTICS)
                .share_mode(READ | WRITE);
        } else {
            options.share_mode(READ);
        }
    }
    let file = options.open(path)?;
    if file.metadata()?.is_dir() != directory {
        return Err(io::Error::other("project entry changed type"));
    }
    Ok(file)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Project {
    chosen: PathBuf,
    root: PathBuf,
    directory: Id,
    config: Id,
    settings: Arc<str>,
}

#[derive(Debug)]
pub(super) struct Guard {
    _directory: File,
    _config: File,
}

impl Project {
    pub fn capture(path: &Path) -> io::Result<Self> {
        Ok(Self::read(path)?.0)
    }

    fn read(path: &Path) -> io::Result<(Self, Guard)> {
        let chosen = std::path::absolute(path)?;
        let root = paths::presentation(fs::canonicalize(&chosen)?);
        let directory = open(&root, true)?;
        let config = open(&root.join("project.godot"), false)?;
        let mut text = String::new();
        (&config).read_to_string(&mut text)?;
        let project = Self {
            chosen,
            root,
            directory: identity(&directory)?,
            config: identity(&config)?,
            settings: text.into(),
        };
        Ok((
            project,
            Guard {
                _directory: directory,
                _config: config,
            },
        ))
    }

    pub fn dir(&self) -> &Path {
        &self.root
    }

    pub fn settings(&self) -> &str {
        &self.settings
    }

    pub(super) fn pin(&self) -> io::Result<Guard> {
        let (now, guard) = Self::read(&self.chosen)?;
        if &now != self {
            return Err(io::Error::other("the selected Godot project changed"));
        }
        Ok(guard)
    }
}

/// The session thread owns this value until its process has ended.
#[derive(Debug)]
pub struct Installed {
    pub(super) library: PathBuf,
    pub(super) _lock: File,
    pub(super) project: Option<Project>,
    pub(super) _guard: Option<Guard>,
    pub(super) descriptor: Vec<u8>,
    pub(super) size: u64,
    pub(super) sum: u64,
}

impl Installed {
    pub fn library(&self) -> &Path {
        &self.library
    }

    pub fn check(&self) -> io::Result<()> {
        if let Some(project) = &self.project {
            drop(project.pin()?);
        }
        let missing = || io::Error::other("the installed extension is incomplete");
        let owned = self
            .library
            .parent()
            .and_then(Path::parent)
            .ok_or_else(missing)?;
        let root = owned.parent().ok_or_else(missing)?;
        paths::ordinary(owned, true)?;
        paths::ordinary(self.library.parent().ok_or_else(missing)?, true)?;
        paths::ordinary(&root.join(".godot"), true)?;
        let descriptor = paths::read(&owned.join(super::EXT), super::TEXT)?;
        let list = paths::read(&root.join(".godot/extension_list.cfg"), super::TEXT)?
            .ok_or_else(missing)?;
        if descriptor.as_ref() != Some(&self.descriptor) || super::registered(&list)? != list {
            return Err(io::Error::other("the extension registration changed"));
        }
        let bytes = paths::read(&self.library, self.size)?.ok_or_else(missing)?;
        let mut hash = compiler::Fnv::new();
        hash.feed(&bytes);
        if (bytes.len() as u64, hash.finish()) != (self.size, self.sum) {
            return Err(io::Error::other("the installed library changed"));
        }
        Ok(())
    }
}
