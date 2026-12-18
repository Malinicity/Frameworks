//! Paths that a build or an installation is allowed to touch.
//!
//! Every level of a managed tree is checked to be what it claims to be: no
//! reparse point stands in for a directory or a file, names are unambiguous,
//! and an existing file is never truncated in place.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A relative path made of ordinary names only.
pub(crate) fn plain(path: &Path) -> io::Result<()> {
    if path.as_os_str().is_empty() {
        return Err(io::Error::other("empty path"));
    }
    for part in path.components() {
        let Component::Normal(name) = part else {
            return Err(io::Error::other("path outside owned directory"));
        };
        let text = name
            .to_str()
            .ok_or_else(|| io::Error::other("invalid generated path"))?;
        if text.contains(':') || text.ends_with(['.', ' ']) || text.chars().any(char::is_control) {
            return Err(io::Error::other("ambiguous generated name"));
        }
        if reserved(text) {
            return Err(io::Error::other("reserved device name"));
        }
    }
    Ok(())
}

/// Whether Windows treats `name` as a device, whatever its extension says.
fn reserved(name: &str) -> bool {
    let stem = match name.split_once('.') {
        Some((stem, _)) => stem,
        None => name,
    };
    let stem = stem.trim_end().to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.chars().all(|c| c.is_ascii_digit()))
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

/// `path` is a directory or a regular file, as asked, and not a link.
pub(crate) fn ordinary(path: &Path, directory: bool) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE: u32 = 0x400;
        if meta.file_attributes() & REPARSE != 0 {
            return Err(io::Error::other("reparse point in managed path"));
        }
    }
    if meta.file_type().is_symlink()
        || (directory && !meta.is_dir())
        || (!directory && !meta.is_file())
    {
        return Err(io::Error::other("unexpected managed path type"));
    }
    Ok(())
}

/// Whether something is there. Only "not found" counts as absent.
pub(crate) fn present(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Create the directory `name` under `parent` when it is missing and check
/// that it is one, not a link to another place.
pub(crate) fn descend(parent: &Path, name: &str) -> io::Result<PathBuf> {
    plain(Path::new(name))?;
    let path = parent.join(name);
    match fs::create_dir(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    ordinary(&path, true)?;
    Ok(path)
}

/// The bytes of a regular file of at most `limit`, or `None` when it is not
/// there.
pub(crate) fn read(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    if !present(path)? {
        return Ok(None);
    }
    ordinary(path, false)?;
    let mut bytes = Vec::new();
    io::Read::read_to_end(
        &mut io::Read::take(File::open(path)?, limit + 1),
        &mut bytes,
    )?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("a managed file is larger than it can be"));
    }
    Ok(Some(bytes))
}

pub(crate) fn new_file(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut file: File = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(data)?;
    file.sync_all()
}

/// A name beside `path` that no other writer of this process or another takes.
pub(crate) fn sibling(path: &Path) -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("a path without a name"))?;
    let turn = NEXT.fetch_add(1, Ordering::Relaxed);
    let unique = [
        name,
        ".",
        &std::process::id().to_string(),
        ".",
        &turn.to_string(),
        ".tmp",
    ]
    .concat();
    Ok(path.with_file_name(unique))
}

/// Put `data` at `path`, which must hold exactly `before` when this is
/// called, staging it in `scratch` on the same volume. A new file is published
/// by a link that fails if something appeared meanwhile; a replacement is
/// renamed over the name, so no hard link to the old file is written through.
/// No `data` removes a file this caller made.
pub(crate) fn replace(
    path: &Path,
    scratch: &Path,
    before: Option<&[u8]>,
    data: Option<&[u8]>,
) -> io::Result<()> {
    let limit = before.map_or(0, <[u8]>::len).max(1 << 20) as u64;
    if read(path, limit)?.as_deref() != before {
        return Err(io::Error::other(
            ["changed by someone else: ", &path.to_string_lossy()].concat(),
        ));
    }
    let Some(data) = data else {
        return if before.is_some() {
            fs::remove_file(path)
        } else {
            Ok(())
        };
    };
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("a path without a name"))?;
    let staged = sibling(&scratch.join(name))?;
    new_file(&staged, data)?;
    let published = if before.is_some() {
        fs::rename(&staged, path)
    } else {
        fs::hard_link(&staged, path).and_then(|()| fs::remove_file(&staged))
    };
    if published.is_err() && present(&staged)? {
        fs::remove_file(&staged)?;
    }
    published
}

/// Make `dir`, complete with the file `marker` holding `proof` and whatever
/// `fill` puts beside it, and give it its name in one rename. Returns false
/// when it was already there, made by this caller or by someone else.
pub(crate) fn claim(
    dir: &Path,
    marker: &str,
    proof: &[u8],
    fill: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<bool> {
    if present(dir)? {
        return Ok(false);
    }
    let staged = sibling(dir)?;
    fs::create_dir(&staged)?;
    new_file(&staged.join(marker), proof)?;
    fill(&staged)?;
    match fs::rename(&staged, dir) {
        Ok(()) => Ok(true),
        Err(_) if present(dir)? => {
            fs::remove_dir_all(&staged)?;
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// A canonical path spelled the way tools and debug symbols write it: without
/// the extended prefix of a drive. A network path keeps its own spelling.
pub(crate) fn presentation(path: PathBuf) -> PathBuf {
    let plain = path.to_str().and_then(|text| {
        let rest = text.strip_prefix(r"\\?\")?;
        (rest.as_bytes().get(1) == Some(&b':')).then(|| PathBuf::from(rest))
    });
    match plain {
        Some(plain) => plain,
        None => path,
    }
}
