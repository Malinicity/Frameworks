//! Single-file publication: stage, verify, revalidate, then give it its name.

use super::swap::{Swapped, exchange, swap};
use super::{Base, Expect, Loaded, StoreError, nonce, resolve};
use rustix::io::Errno;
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
    /// Swap what two existing names lead to, in one step.
    fn exchange(&self, staged: &Path, destination: &Path) -> io::Result<()>;
    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()>;
    fn remove(&self, path: &Path) -> io::Result<()>;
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

    fn exchange(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        #[cfg(test)]
        if cut::refuses(destination) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        exchange(staged, destination)
    }

    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        fs::rename(staged, destination)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }
}

pub fn classify(error: &io::Error) -> StoreError {
    match error.kind() {
        io::ErrorKind::NotFound => StoreError::NotFound,
        io::ErrorKind::PermissionDenied => StoreError::Denied,
        io::ErrorKind::AlreadyExists => StoreError::Exists,
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => StoreError::DiskFull,
        io::ErrorKind::ResourceBusy | io::ErrorKind::ExecutableFileBusy => StoreError::Busy,
        _ => StoreError::Io,
    }
}

/// A file system without hard links, such as FAT, refuses them as not
/// permitted.
fn classify_link(error: &io::Error) -> StoreError {
    if error.kind() == io::ErrorKind::Unsupported
        || Errno::from_io_error(error) == Some(Errno::PERM)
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
    let document = Box::new(decode(text).map_err(StoreError::Format)?);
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
    /// Another program wrote the file as it was replaced, and what it wrote
    /// stays under the staging name.
    OtherKept,
}

impl Warning {
    pub const fn message(self) -> &'static str {
        match self {
            Self::StagingLeft => "Saved · a temporary file could not be removed from the folder",
            Self::Unconfirmed => "Not confirmed · the file could not be read back as written",
            Self::OtherKept => {
                "Saved · another program's changes were kept in a temporary file in the folder"
            }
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
        Ok(staging) => {
            let base = Base::of(bytes);
            let leftover = staging == Staging::Spent && files.remove(&staged).is_err();
            let confirmed = files
                .read(path, bytes.len())
                .is_ok_and(|current| Base::of(&current) == base);
            let warning = if staging == Staging::OthersContent {
                Some(Warning::OtherKept)
            } else if !confirmed {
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

pub(super) fn staging_path(path: &Path) -> Result<PathBuf, StoreError> {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().ok_or(StoreError::InvalidPath)?);
    name.push(".");
    name.push(nonce().to_string());
    name.push(".tmp");
    Ok(path.with_file_name(name))
}

/// Whether `staged` has the place and the name `staging_path` gives the
/// staging files of `path`.
pub(super) fn is_staging_of(staged: &Path, path: &Path) -> bool {
    let parts = || {
        let name = staged.file_name()?.to_str()?;
        let of = path.file_name()?.to_str()?;
        let rest = name.strip_prefix('.')?.strip_prefix(of)?;
        rest.strip_prefix('.')?.strip_suffix(".tmp")
    };
    let numbered =
        |nonce: &str| !nonce.is_empty() && nonce.bytes().all(|byte| byte.is_ascii_digit());
    staged.parent() == path.parent() && parts().is_some_and(numbered)
}

/// What the staging name leads to after a commit.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Staging {
    /// Nothing: it was renamed to the destination.
    Gone,
    /// A name that is no longer needed, to be removed.
    Spent,
    /// What another program wrote, which stays.
    OthersContent,
}

/// Everything up to and including the single operation that names the new content.
fn commit(
    files: &impl Fs,
    staged: &Path,
    path: &Path,
    bytes: &[u8],
    expect: Expect,
) -> Result<Staging, StoreError> {
    files
        .fill(staged, bytes)
        .map_err(|error| classify(&error))?;
    let written = files
        .read(staged, bytes.len())
        .map_err(|error| classify(&error))?;
    if written != bytes {
        return Err(StoreError::Unverified);
    }
    // The destination was authorized as a resolved path. A link swapped in
    // since then would redirect the write.
    if expect != Expect::Owned && files.resolve(path)? != path {
        return Err(StoreError::Moved);
    }
    match expect {
        Expect::Absent => files
            .link(staged, path)
            .map(|()| Staging::Spent)
            .map_err(|error| classify_link(&error)),
        Expect::Matches(expected) => match swap(files, staged, path, expected) {
            Swapped::Done => Ok(Staging::Spent),
            Swapped::Refused(error) => Err(error),
            Swapped::Kept => Ok(Staging::OthersContent),
        },
        Expect::Owned => files
            .replace(staged, path)
            .map(|()| Staging::Gone)
            .map_err(|error| classify(&error)),
    }
}

/// Clear `bytes` of schema `schema` to replace a file that still holds `base`.
/// A file is only replaced by content in a newer schema than its own once the
/// user has allowed it, and then a verified copy of it is kept next to it first.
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
    match declared_schema(&current).filter(|found| *found < schema) {
        None => Ok(()),
        Some(_) if !allowed => Err(StoreError::OlderFormat),
        Some(older) => backup(files, path, &current, older),
    }
}

/// The schema a document's first line declares, if it declares one.
fn declared_schema(bytes: &[u8]) -> Option<u32> {
    let header = std::str::from_utf8(bytes).ok()?.lines().next()?;
    header.strip_prefix("frameworks-document ")?.parse().ok()
}

const BACKUPS: u8 = 99;

fn backup(files: &impl Fs, path: &Path, bytes: &[u8], schema: u32) -> Result<(), StoreError> {
    for number in 1..=BACKUPS {
        let mut extension = String::from("v");
        extension.push_str(&schema.to_string());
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

/// One destination whose replacement is refused, to cut a save off half way.
/// No file system call of a test without the rights of the system does that.
#[cfg(test)]
pub(crate) mod cut {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    thread_local! {
        static REFUSED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    /// Replacements are refused while this is held.
    pub(crate) struct Refusing;

    pub(crate) fn refusing(destination: &Path) -> Refusing {
        REFUSED.set(destination.canonicalize().ok());
        Refusing
    }

    impl Drop for Refusing {
        fn drop(&mut self) {
            REFUSED.set(None);
        }
    }

    pub(super) fn refuses(destination: &Path) -> bool {
        let found = destination.canonicalize().ok();
        REFUSED.with_borrow(|held| found.is_some() && *held == found)
    }
}
