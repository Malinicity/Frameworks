//! Single-file publication: stage, verify, revalidate, then give it its name.

use super::{Base, Expect, Loaded, StoreError, nonce, resolve};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use visual::document::{MAX_BYTES, decode};

/// The external effects of a publication. Tests substitute failing steps.
pub trait Fs {
    /// Read at most `limit` bytes plus one, so callers can detect oversize input.
    fn read(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>>;
    /// Create `path` exclusively and empty. Only success makes it the caller's.
    fn create(&self, path: &Path) -> io::Result<()>;
    /// Write and sync the content of a file obtained through `create`.
    fn fill(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    fn resolve(&self, path: &Path) -> Result<PathBuf, StoreError>;
    /// Give the staged file `destination` as a name, failing if it is taken.
    fn link(&self, staged: &Path, destination: &Path) -> io::Result<()>;
    /// Read `path` through a handle that denies other writers until dropped.
    fn hold(&self, path: &Path) -> io::Result<Held>;
    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()>;
    fn remove(&self, path: &Path) -> io::Result<()>;
}

/// Content read under a guard. The guard lives as long as this value.
pub struct Held {
    pub bytes: Vec<u8>,
    pub _guard: Option<File>,
}

pub struct Disk;

fn read_from(file: &File, limit: usize) -> io::Result<Vec<u8>> {
    let bound = u64::try_from(limit)
        .map_err(|_| io::ErrorKind::OutOfMemory)?
        .saturating_add(1);
    let size = file.metadata()?.len().min(bound);
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(usize::try_from(size).map_err(|_| io::ErrorKind::OutOfMemory)?)
        .map_err(|_| io::ErrorKind::OutOfMemory)?;
    file.take(bound).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(windows)]
fn guarded(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const SHARE_READ: u32 = 1;
    // Deletion stays shared so the guarded file can be replaced by rename.
    const SHARE_DELETE: u32 = 4;
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ | SHARE_DELETE)
        .open(path)
}

#[cfg(not(windows))]
fn guarded(path: &Path) -> io::Result<File> {
    File::open(path)
}

impl Fs for Disk {
    fn read(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        read_from(&File::open(path)?, limit)
    }

    fn create(&self, path: &Path) -> io::Result<()> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map(drop)
    }

    fn fill(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).truncate(true).open(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }

    fn resolve(&self, path: &Path) -> Result<PathBuf, StoreError> {
        resolve(path)
    }

    fn link(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        fs::hard_link(staged, destination)
    }

    fn hold(&self, path: &Path) -> io::Result<Held> {
        let file = guarded(path)?;
        Ok(Held {
            bytes: read_from(&file, MAX_BYTES)?,
            _guard: Some(file),
        })
    }

    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        fs::rename(staged, destination)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }
}

const SHARING_VIOLATION: i32 = 32;
const LOCK_VIOLATION: i32 = 33;
/// `ERROR_INVALID_FUNCTION`: what FAT and exFAT answer to a hard link request.
const INVALID_FUNCTION: i32 = 1;
const NOT_SUPPORTED: i32 = 50;

pub(super) fn classify(error: &io::Error) -> StoreError {
    if cfg!(windows)
        && matches!(
            error.raw_os_error(),
            Some(SHARING_VIOLATION | LOCK_VIOLATION)
        )
    {
        return StoreError::Busy;
    }
    match error.kind() {
        io::ErrorKind::NotFound => StoreError::NotFound,
        io::ErrorKind::PermissionDenied => StoreError::Denied,
        io::ErrorKind::AlreadyExists => StoreError::Exists,
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => StoreError::DiskFull,
        io::ErrorKind::ResourceBusy => StoreError::Busy,
        _ => StoreError::Io,
    }
}

fn classify_link(error: &io::Error) -> StoreError {
    if error.kind() == io::ErrorKind::Unsupported
        || (cfg!(windows) && matches!(error.raw_os_error(), Some(INVALID_FUNCTION | NOT_SUPPORTED)))
    {
        StoreError::Unsupported
    } else {
        classify(error)
    }
}

/// Read and parse a document. Opening never writes.
pub fn load(files: &impl Fs, path: &Path) -> Result<Loaded, StoreError> {
    let path = files.resolve(path)?;
    let bytes = files
        .read(&path, MAX_BYTES)
        .map_err(|error| classify(&error))?;
    if bytes.len() > MAX_BYTES {
        return Err(StoreError::TooLarge);
    }
    let base = Base::of(&bytes);
    let text = std::str::from_utf8(&bytes).map_err(|_| StoreError::NotText)?;
    let document = decode(text).map_err(StoreError::Format)?;
    Ok(Loaded {
        path,
        base,
        document,
    })
}

/// Something that went wrong after the destination already held the new bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Warning {
    /// The private staging file could not be removed.
    StagingLeft,
    /// The destination could not be read back as written.
    Unconfirmed,
}

impl Warning {
    pub const fn message(self) -> &'static str {
        match self {
            Self::StagingLeft => "Saved · a temporary file could not be removed from the folder",
            Self::Unconfirmed => "Saved · the file changed or became unreadable right afterwards",
        }
    }
}

/// A publication that committed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Published {
    pub base: Base,
    pub warning: Option<Warning>,
}

/// A publication that did not commit: the destination was not replaced.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Failed {
    pub error: StoreError,
    /// The staging file created for this attempt could not be removed.
    pub staging_left: bool,
}

/// Publish `bytes` at `path`. `Err` means the destination was not touched by
/// this call; `Ok` means it was, possibly with a warning about what followed.
pub fn publish(
    files: &impl Fs,
    path: &Path,
    bytes: &[u8],
    expect: Expect,
) -> Result<Published, Failed> {
    let untouched = |error| Failed {
        error,
        staging_left: false,
    };
    let staged = staging_path(path).map_err(untouched)?;
    // A name that already exists belongs to someone else and is never removed.
    files
        .create(&staged)
        .map_err(|error| untouched(classify(&error)))?;
    match commit(files, &staged, path, bytes, expect) {
        Ok(()) => {
            let base = Base::of(bytes);
            let leftover = expect == Expect::Absent && files.remove(&staged).is_err();
            let confirmed = files
                .read(path, bytes.len())
                .is_ok_and(|current| Base::of(&current) == base);
            let warning = if !confirmed {
                Some(Warning::Unconfirmed)
            } else if leftover {
                Some(Warning::StagingLeft)
            } else {
                None
            };
            Ok(Published { base, warning })
        }
        Err(error) => Err(Failed {
            error,
            staging_left: files.remove(&staged).is_err(),
        }),
    }
}

fn staging_path(path: &Path) -> Result<PathBuf, StoreError> {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().ok_or(StoreError::InvalidPath)?);
    name.push(".");
    name.push(nonce().to_string());
    name.push(".tmp");
    Ok(path.with_file_name(name))
}

/// Everything up to and including the single operation that names the new content.
fn commit(
    files: &impl Fs,
    staged: &Path,
    path: &Path,
    bytes: &[u8],
    expect: Expect,
) -> Result<(), StoreError> {
    files
        .fill(staged, bytes)
        .map_err(|error| classify(&error))?;
    let written = files
        .read(staged, bytes.len())
        .map_err(|error| classify(&error))?;
    if written != bytes {
        return Err(StoreError::Unverified);
    }
    // The destination was authorized as a resolved path. A link or junction
    // swapped in since then would redirect the write.
    if expect != Expect::Owned && files.resolve(path)? != path {
        return Err(StoreError::Moved);
    }
    match expect {
        Expect::Absent => files
            .link(staged, path)
            .map_err(|error| classify_link(&error)),
        Expect::Matches(expected) => {
            let held = match files.hold(path) {
                Ok(held) => held,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Err(StoreError::Changed);
                }
                Err(error) => return Err(classify(&error)),
            };
            if Base::of(&held.bytes) != expected {
                return Err(StoreError::Changed);
            }
            let replaced = files
                .replace(staged, path)
                .map_err(|error| classify(&error));
            drop(held);
            replaced
        }
        Expect::Owned => files
            .replace(staged, path)
            .map_err(|error| classify(&error)),
    }
}

/// Clear `bytes` of schema `schema` to replace a file that still holds `base`.
/// A file in schema 1 is only replaced by a newer schema once the user has
/// allowed it, and then a verified copy of it is kept next to it first.
pub fn admit_format(
    files: &impl Fs,
    path: &Path,
    base: Base,
    schema: u32,
    allowed: bool,
) -> Result<(), StoreError> {
    if schema == 1 {
        return Ok(());
    }
    let current = match files.read(path, MAX_BYTES) {
        Ok(bytes) if Base::of(&bytes) == base => bytes,
        // A missing or changed file is the publication's conflict to report.
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(classify(&error)),
    };
    let older = std::str::from_utf8(&current)
        .ok()
        .and_then(|text| text.lines().next())
        .is_some_and(|header| header == OLDER_HEADER);
    match (older, allowed) {
        (false, _) => Ok(()),
        (true, false) => Err(StoreError::OlderFormat),
        (true, true) => backup(files, path, &current),
    }
}

const OLDER_HEADER: &str = "frameworks-document 1";
const BACKUPS: u8 = 99;

fn backup(files: &impl Fs, path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    for number in 1..=BACKUPS {
        let mut extension = String::from("v1");
        if number > 1 {
            extension.push('-');
            extension.push_str(&number.to_string());
        }
        extension.push_str(".bak");
        let target = path.with_extension(&extension);
        match files.read(&target, bytes.len()) {
            Ok(kept) if kept == bytes => return Ok(()),
            // Another backup already has this name.
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return match publish(files, &target, bytes, Expect::Absent) {
                    Ok(Published {
                        warning: Some(Warning::Unconfirmed),
                        ..
                    }) => Err(StoreError::Unverified),
                    Ok(_) => Ok(()),
                    Err(failed) => Err(failed.error),
                };
            }
            Err(error) => return Err(classify(&error)),
        }
    }
    Err(StoreError::Exists)
}

/// What a destination holds right now, as the expectation a later publication
/// must still find there.
pub fn observe(files: &impl Fs, path: &Path) -> Result<Expect, StoreError> {
    match files.read(path, MAX_BYTES) {
        Ok(bytes) => Ok(Expect::Matches(Base::of(&bytes))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Expect::Absent),
        Err(error) => Err(classify(&error)),
    }
}

/// Whether two resolved paths name one file, including through hard links.
/// A missing file is only the same as an identical path.
pub fn same_file(first: &Path, second: &Path) -> bool {
    first == second || aliased(first, second)
}

#[cfg(windows)]
fn aliased(first: &Path, second: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt as _;
    let Ok(exclusive) = OpenOptions::new().read(true).share_mode(0).open(first) else {
        return false;
    };
    let blocked =
        File::open(second).is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION));
    drop(exclusive);
    // Without the exclusive handle it must open, or some other program held it.
    blocked && File::open(second).is_ok()
}

#[cfg(not(windows))]
fn aliased(_first: &Path, _second: &Path) -> bool {
    false
}
