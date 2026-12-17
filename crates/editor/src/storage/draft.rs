//! Recovery drafts: checksummed snapshots kept outside the document's folder.

use super::{Base, Disk, Expect, Fs as _, StoreError, disk, publish};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use visual::document::{DocumentData, DocumentId, decode, encode};

const HEADER: &str = "frameworks-draft 1";
const EXTENSION: &str = "fwdraft";
const LOCK_EXTENSION: &str = "lock";
/// Drafts inspected per scan; older leftovers stay on disk until handled.
const MAX_SCANNED: usize = 64;

/// The file a draft diverged from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Origin {
    pub path: PathBuf,
    pub base: Base,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Draft {
    pub origin: Option<Origin>,
    pub document: DocumentData,
}

/// One draft file found on disk, readable or not.
#[derive(Clone, Debug)]
pub struct Found {
    pub file: PathBuf,
    pub draft: Result<Draft, StoreError>,
}

pub fn directory() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("FRAMEWORKS_STATE") {
        return Some(PathBuf::from(explicit).join("recovery"));
    }
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Frameworks").join("recovery"))
}

/// Stable name per owning process, document and editing session. The owner
/// comes first so a scan can tell whether that process is still running.
pub fn file_name(owner: u64, document: DocumentId, session: u64) -> String {
    let mut name = owner.to_string();
    name.push('-');
    name.push_str(&document.number().to_string());
    name.push('-');
    name.push_str(&session.to_string());
    name.push('.');
    name.push_str(EXTENSION);
    name
}

/// Header: format line, origin path (may be empty), origin base, checksum of
/// the document text. The remainder is the document in its ordinary format.
pub fn write(file: &Path, draft: &Draft) -> Result<(), StoreError> {
    let body = encode(&draft.document).map_err(StoreError::Format)?;
    let mut text = String::from(HEADER);
    text.push('\n');
    let base = match &draft.origin {
        Some(origin) => {
            let path = origin.path.to_str().ok_or(StoreError::InvalidPath)?;
            if path.contains(['\n', '\r']) {
                return Err(StoreError::InvalidPath);
            }
            text.push_str(path);
            origin.base
        }
        None => Base { length: 0, hash: 0 },
    };
    for value in [base.length, base.hash, Base::of(body.as_bytes()).hash] {
        text.push('\n');
        text.push_str(&value.to_string());
    }
    text.push('\n');
    text.push_str(&body);
    let folder = file.parent().ok_or(StoreError::InvalidPath)?;
    std::fs::create_dir_all(folder).map_err(|error| disk::classify(&error))?;
    publish(&Disk, file, text.as_bytes(), Expect::Any).map(|_| ())
}

pub fn read(file: &Path) -> Result<Draft, StoreError> {
    let bytes = Disk.read(file).map_err(|error| disk::classify(&error))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| StoreError::Damaged)?;
    let mut parts = text.splitn(6, '\n');
    let mut next = || parts.next().ok_or(StoreError::Damaged);
    if next()? != HEADER {
        return Err(StoreError::Damaged);
    }
    let path = next()?;
    let mut number =
        || -> Result<u64, StoreError> { next()?.parse().map_err(|_| StoreError::Damaged) };
    let base = Base {
        length: number()?,
        hash: number()?,
    };
    let checksum = number()?;
    let body = next()?;
    if Base::of(body.as_bytes()).hash != checksum {
        return Err(StoreError::Damaged);
    }
    Ok(Draft {
        origin: (!path.is_empty()).then(|| Origin {
            path: PathBuf::from(path),
            base,
        }),
        document: decode(body).map_err(|_| StoreError::Damaged)?,
    })
}

fn lock_path(folder: &Path, owner: u64) -> PathBuf {
    let mut name = owner.to_string();
    name.push('.');
    name.push_str(LOCK_EXTENSION);
    folder.join(name)
}

/// Proof that a process owns the drafts named after it. The operating system
/// releases the lock when the process ends, however it ends.
pub struct Ownership {
    path: PathBuf,
    _lock: File,
}

impl Ownership {
    pub fn claim(folder: &Path, owner: u64) -> Result<Self, StoreError> {
        fs::create_dir_all(folder).map_err(|error| disk::classify(&error))?;
        let path = lock_path(folder, owner);
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|error| disk::classify(&error))?;
        match lock.try_lock() {
            Ok(()) => Ok(Self { path, _lock: lock }),
            Err(TryLockError::WouldBlock) => Err(StoreError::Busy),
            Err(TryLockError::Error(error)) => Err(disk::classify(&error)),
        }
    }

    /// Give up ownership and remove the lock file.
    pub fn release(self) -> Result<(), StoreError> {
        let Self { path, _lock } = self;
        drop(_lock);
        remove(&path)
    }
}

fn owner_of(file: &Path) -> Option<u64> {
    file.file_name()?.to_str()?.split_once('-')?.0.parse().ok()
}

fn is_running(folder: &Path, owner: u64) -> Result<bool, StoreError> {
    let lock = match File::open(lock_path(folder, owner)) {
        Ok(lock) => lock,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(disk::classify(&error)),
    };
    match lock.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(error)) => Err(disk::classify(&error)),
    }
}

/// Remove the lock file of a process that ended without releasing it. Its
/// drafts, if any, stay and are offered for recovery.
fn clear_stale_lock(folder: &Path, file: &Path) -> Result<(), StoreError> {
    let owner = file
        .file_stem()
        .and_then(|stem| stem.to_str()?.parse::<u64>().ok());
    match owner {
        Some(owner) if !is_running(folder, owner)? => remove(file),
        _ => Ok(()),
    }
}

/// List the drafts in a folder that no running editor owns. A missing folder
/// means there are none.
pub fn scan(folder: &Path) -> Result<Vec<Found>, StoreError> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(disk::classify(&error)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let file = entry.map_err(|error| disk::classify(&error))?.path();
        if file
            .extension()
            .is_some_and(|value| value == LOCK_EXTENSION)
        {
            clear_stale_lock(folder, &file)?;
            continue;
        }
        if file.extension().is_some_and(|value| value == EXTENSION) {
            if let Some(owner) = owner_of(&file)
                && is_running(folder, owner)?
            {
                continue;
            }
            found.push(Found {
                draft: read(&file),
                file,
            });
            if found.len() == MAX_SCANNED {
                break;
            }
        }
    }
    found.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(found)
}

/// Move a draft under a new owner's name.
pub fn transfer(from: &Path, to: &Path) -> Result<(), StoreError> {
    fs::rename(from, to).map_err(|error| disk::classify(&error))
}

/// Remove a draft. A draft that is already gone is a success.
pub fn remove(file: &Path) -> Result<(), StoreError> {
    match Disk.remove(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(disk::classify(&error)),
        _ => Ok(()),
    }
}
