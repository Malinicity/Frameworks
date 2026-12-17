//! Single-file publication: stage, verify, revalidate, then replace by name.

use super::{Base, Expect, Loaded, StoreError, nonce, resolve};
use std::fs::{self, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use visual::document::{MAX_BYTES, decode};

/// The external effects of a publication. Tests substitute failing steps.
pub trait Fs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// Create `path` exclusively, write all bytes and sync them.
    fn stage(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Give the staged file its name only if that name is free.
    fn publish_new(&self, staged: &Path, destination: &Path) -> io::Result<()>;
    fn publish_over(&self, staged: &Path, destination: &Path) -> io::Result<()>;
    fn remove(&self, path: &Path) -> io::Result<()>;
}

pub struct Disk;

impl Fs for Disk {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let file = fs::File::open(path)?;
        let limit = MAX_BYTES as u64 + 1;
        let size = file.metadata()?.len().min(limit);
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(usize::try_from(size).map_err(|_| io::ErrorKind::OutOfMemory)?)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        file.take(limit).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn stage(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }

    fn publish_new(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        match fs::hard_link(staged, destination) {
            Ok(()) => fs::remove_file(staged),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
            // Volumes without hard links: claim the name exclusively first.
            Err(_) => {
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(destination)?;
                if let Err(error) = fs::rename(staged, destination) {
                    fs::remove_file(destination)?;
                    return Err(error);
                }
                Ok(())
            }
        }
    }

    fn publish_over(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        fs::rename(staged, destination)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }
}

const SHARING_VIOLATION: i32 = 32;
const LOCK_VIOLATION: i32 = 33;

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

/// Read and parse a document. Opening never writes.
pub fn load(files: &impl Fs, path: &Path) -> Result<Loaded, StoreError> {
    let path = resolve(path)?;
    let bytes = files.read(&path).map_err(|error| classify(&error))?;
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

/// Publish `bytes` at `path`. On any error the previous destination is left
/// as it was and the staging file created here is removed.
pub fn publish(
    files: &impl Fs,
    path: &Path,
    bytes: &[u8],
    expect: Expect,
) -> Result<Base, StoreError> {
    let staged = staging_path(path)?;
    let result = stage_and_publish(files, &staged, path, bytes, expect);
    if result.is_err() {
        match files.remove(&staged) {
            Ok(()) => {}
            // Nothing was staged, or cleanup is impossible; the primary error stands.
            Err(_cleanup) => {}
        }
    }
    result
}

fn staging_path(path: &Path) -> Result<PathBuf, StoreError> {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().ok_or(StoreError::InvalidPath)?);
    name.push(".");
    name.push(nonce().to_string());
    name.push(".tmp");
    Ok(path.with_file_name(name))
}

fn stage_and_publish(
    files: &impl Fs,
    staged: &Path,
    path: &Path,
    bytes: &[u8],
    expect: Expect,
) -> Result<Base, StoreError> {
    let base = Base::of(bytes);
    files
        .stage(staged, bytes)
        .map_err(|error| classify(&error))?;
    let written = files.read(staged).map_err(|error| classify(&error))?;
    if Base::of(&written) != base {
        return Err(StoreError::Unverified);
    }
    match expect {
        Expect::Absent => {
            files
                .publish_new(staged, path)
                .map_err(|error| classify(&error))?;
            return Ok(base);
        }
        Expect::Matches(expected) => match files.read(path) {
            Ok(current) if Base::of(&current) == expected => {}
            Ok(_) => return Err(StoreError::Changed),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(StoreError::Changed);
            }
            Err(error) => return Err(classify(&error)),
        },
        Expect::Any => {}
    }
    files
        .publish_over(staged, path)
        .map_err(|error| classify(&error))?;
    Ok(base)
}
