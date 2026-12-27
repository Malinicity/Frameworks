//! Recovery drafts: checksummed snapshots kept outside the document's folder.

use super::held::{self, Held};
use super::{Base, Disk, Expect, Fs as _, StoreError, disk, publish};
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use visual::document::{DocumentData, DocumentId, MAX_BYTES, decode, encode};

const HEADER: &str = "frameworks-draft 1";
/// The header carries a path and three numbers in front of a whole document.
/// Writing and reading admit the same size.
const MAX_DRAFT_BYTES: usize = MAX_BYTES + 128 * 1024;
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
    /// The bytes that were listed. Without them nothing may be taken or
    /// discarded, because no later read could show it is the same file.
    pub observed: Result<Base, StoreError>,
    /// What those bytes parse as.
    pub draft: Result<Draft, StoreError>,
}

impl Found {
    fn inspect(file: PathBuf) -> Self {
        let (observed, draft) = match bytes(&file) {
            Ok(bytes) => (Ok(Base::of(&bytes)), parse(&bytes)),
            Err(error) => (Err(error), Err(error)),
        };
        Self {
            file,
            observed,
            draft,
        }
    }
}

pub fn directory() -> Option<PathBuf> {
    let state = state(
        std::env::var_os("FRAMEWORKS_STATE"),
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("HOME"),
    )?;
    Some(state.join("recovery"))
}

/// The state folder of this user: the one `FRAMEWORKS_STATE` names, else
/// `frameworks` under `XDG_STATE_HOME`, else under `.local/state` in the home
/// folder. A relative `XDG_STATE_HOME` or home folder names nothing.
fn state(
    explicit: Option<OsString>,
    named: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    if let Some(explicit) = explicit {
        return Some(PathBuf::from(explicit));
    }
    let absolute = |held: OsString| Some(PathBuf::from(held)).filter(|path| path.is_absolute());
    named
        .and_then(absolute)
        .or_else(|| {
            home.and_then(absolute)
                .map(|home| home.join(".local/state"))
        })
        .map(|base| base.join("frameworks"))
}

/// Make `folder` and what is missing above it, open to its user alone: what is
/// kept there says which projects are trusted.
pub(super) fn private_folder(folder: &Path) -> std::io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

#[cfg(test)]
mod state_tests {
    use super::{private_folder, state};
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn held(text: &str) -> Option<OsString> {
        Some(OsString::from(text))
    }

    #[test]
    fn the_state_folder_is_the_named_one_then_the_one_of_the_desktop_then_the_home_one() {
        assert_eq!(
            state(held("/named"), held("/xdg"), held("/home/ada")),
            Some(PathBuf::from("/named"))
        );
        assert_eq!(
            state(None, held("/xdg"), held("/home/ada")),
            Some(PathBuf::from("/xdg/frameworks"))
        );
        for named in [None, held(""), held("relative")] {
            assert_eq!(
                state(None, named, held("/home/ada")),
                Some(PathBuf::from("/home/ada/.local/state/frameworks"))
            );
        }
        assert_eq!(state(None, None, None), None);
        assert_eq!(state(None, None, held("")), None);
    }

    #[test]
    fn a_folder_made_for_state_is_open_to_its_user_alone() -> std::io::Result<()> {
        let root = std::env::temp_dir()
            .join(["frameworks-state-", &std::process::id().to_string()].concat());
        private_folder(&root.join("inner"))?;
        private_folder(&root.join("inner"))?;
        for folder in [root.clone(), root.join("inner")] {
            let mode = std::fs::metadata(folder)?.permissions().mode();
            assert_eq!(mode & 0o077, 0, "{mode:o}");
        }
        std::fs::remove_dir_all(root)
    }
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
    private_folder(folder).map_err(|error| disk::classify(&error))?;
    if text.len() > MAX_DRAFT_BYTES {
        return Err(StoreError::TooLarge);
    }
    publish(&Disk, file, text.as_bytes(), Expect::Owned)
        .map(|_| ())
        .map_err(|failed| failed.error)
}

fn bytes(file: &Path) -> Result<Vec<u8>, StoreError> {
    let bytes = Disk
        .read(file, MAX_DRAFT_BYTES)
        .map_err(|error| disk::classify(&error))?;
    if bytes.len() > MAX_DRAFT_BYTES {
        return Err(StoreError::TooLarge);
    }
    Ok(bytes)
}

#[cfg(test)]
pub fn read(file: &Path) -> Result<Draft, StoreError> {
    parse(&bytes(file)?)
}

fn parse(bytes: &[u8]) -> Result<Draft, StoreError> {
    let text = std::str::from_utf8(bytes).map_err(|_| StoreError::Damaged)?;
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
    _lock: Held,
}

impl Ownership {
    pub fn claim(folder: &Path, owner: u64) -> Result<Self, StoreError> {
        private_folder(folder).map_err(|error| disk::classify(&error))?;
        let path = lock_path(folder, owner);
        match Held::alone(&path, held::created) {
            Ok(Some(lock)) => Ok(Self { path, _lock: lock }),
            Ok(None) => Err(StoreError::Busy),
            Err(error) => Err(disk::classify(&error)),
        }
    }

    /// Give up ownership and remove the lock file.
    pub fn release(self) -> Result<(), StoreError> {
        let Self { path, _lock } = self;
        // The file goes while it is held, so nobody locks one that is leaving.
        let removed = remove(&path);
        drop(_lock);
        removed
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
        Ok(()) => lock
            .unlock()
            .map(|()| false)
            .map_err(|error| disk::classify(&error)),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(error)) => Err(disk::classify(&error)),
    }
}

/// Remove the lock file of a process that ended without releasing it. Its
/// drafts, if any, stay and are offered for recovery.
fn clear_stale_lock(file: &Path) -> Result<(), StoreError> {
    let owner = file
        .file_stem()
        .and_then(|stem| stem.to_str()?.parse::<u64>().ok());
    if owner.is_none() {
        return Ok(());
    }
    // Removed while held, so an owner that is starting does not lose its file.
    match Held::alone(file, |path| File::open(path)) {
        Ok(Some(_stale)) => remove(file),
        Ok(None) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(disk::classify(&error)),
    }
}

/// What a recovery folder offers, including what could not be listed.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub found: Vec<Found>,
    /// Abandoned drafts beyond the scan limit. They stay on disk.
    pub more: usize,
    /// Folder entries the operating system refused to describe, and drafts
    /// whose owner it would not say is running or not.
    pub unreadable: usize,
}

/// List the drafts in a folder that no running editor owns. A missing folder
/// means there are none.
pub fn scan(folder: &Path) -> Result<Scan, StoreError> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Scan::default()),
        Err(error) => return Err(disk::classify(&error)),
    };
    let mut files = Vec::new();
    let mut scan = Scan::default();
    for entry in entries {
        let Ok(entry) = entry else {
            scan.unreadable += 1;
            continue;
        };
        let file = entry.path();
        if file
            .extension()
            .is_some_and(|value| value == LOCK_EXTENSION)
        {
            // Housekeeping: a lock that stays grants nothing and is tried again.
            match clear_stale_lock(&file) {
                Ok(()) | Err(_) => {}
            }
            continue;
        }
        if file.extension().is_some_and(|value| value == EXTENSION) {
            match owner_of(&file).map(|owner| is_running(folder, owner)) {
                Some(Ok(true)) => {}
                // It may be in use by a running editor, so it is not offered.
                Some(Err(_)) => scan.unreadable += 1,
                Some(Ok(false)) | None => files.push(file),
            }
        }
    }
    files.sort();
    scan.more = files.len().saturating_sub(MAX_SCANNED);
    files.truncate(MAX_SCANNED);
    scan.found = files.into_iter().map(Found::inspect).collect();
    Ok(scan)
}

/// Every draft of the folder, each with whether a running editor owns it. They
/// are read and left as they are: no lock is cleared and nothing is claimed.
pub(crate) fn peek(folder: &Path) -> Result<Vec<(Draft, bool)>, StoreError> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(disk::classify(&error)),
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|value| value == EXTENSION))
        .collect();
    files.sort();
    files.truncate(MAX_SCANNED);
    let held = files.into_iter().filter_map(|file| {
        let open = owner_of(&file).map(|owner| is_running(folder, owner));
        // One that was taken or cannot be read is not told.
        let draft = bytes(&file).and_then(|bytes| parse(&bytes)).ok()?;
        Some((draft, matches!(open, Some(Ok(true)))))
    });
    Ok(held.collect())
}

/// Take an abandoned draft for this process under the name `to`. The rename
/// is the claim: of two editors racing for one draft only one still finds it.
/// The claimed file must hold the bytes that were offered, whether or not
/// they parse: two damaged files are not the same draft.
pub fn claim(found: &Found, to: &Path) -> Result<(), StoreError> {
    let offered = found.observed?;
    if to.exists() {
        return Err(StoreError::Exists);
    }
    fs::rename(&found.file, to).map_err(|error| disk::classify(&error))?;
    let held = bytes(to).map(|bytes| Base::of(&bytes));
    if held == Ok(offered) {
        return Ok(());
    }
    give_back(to, &found.file)?;
    Err(StoreError::Changed)
}

/// Return a claimed draft to its former name without replacing anything.
pub fn give_back(claimed: &Path, original: &Path) -> Result<(), StoreError> {
    fs::hard_link(claimed, original).map_err(|error| disk::classify(&error))?;
    remove(claimed)
}

/// Remove a draft. A draft that is already gone is a success.
pub fn remove(file: &Path) -> Result<(), StoreError> {
    match Disk.remove(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(disk::classify(&error)),
        _ => Ok(()),
    }
}
