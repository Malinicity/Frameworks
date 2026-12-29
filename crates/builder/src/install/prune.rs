//! Old version folders leave a project once it has a newer library: each is a
//! whole library with its symbols, and kept for ever they filled the disk.

use super::formats::Record;
use super::{EXT, OWNED, TEXT, engine_made, owned_tree, version_name};
use crate::manifest::library_name;
use crate::paths;
use crate::store::KEPT;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// A version folder that holds its library.
struct Version {
    number: u64,
    name: String,
    folder: PathBuf,
}

/// Remove the version folders nothing needs: those the installation does not
/// name and that are not among the [`KEPT`] last by number. All stay while a
/// change is still to be finished or undone, and one a program holds stays for
/// a later time. What could not be removed is the error; the others still go.
///
/// The caller holds the lock of the project.
pub(super) fn prune(project: &Path) -> io::Result<()> {
    let owned = owned_tree(project)?;
    let state = owned.join("state");
    if paths::present(&state.join("journal"))? || paths::present(&state.join("list.displaced"))? {
        return Ok(());
    }
    let named = named(&owned)?;
    let mut found = Vec::new();
    let mut failed = Vec::new();
    for entry in fs::read_dir(&owned)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Some(number) = number_of(&name) else {
            continue;
        };
        let folder = entry.path();
        let library = folder.join(library_name(number));
        match paths::present(&library) {
            Ok(true) => found.push(Version {
                number,
                name,
                folder,
            }),
            Ok(false) => {}
            Err(error) => failed.push(error.to_string()),
        }
    }
    found.sort_by(|a, b| (b.number, &b.name).cmp(&(a.number, &a.name)));
    for version in found.iter().skip(KEPT) {
        if !named.contains(&version.name)
            && let Err(error) = remove(&version.folder, version.number)
        {
            failed.push(error.to_string());
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(failed.join("; ")))
    }
}

/// The number of the library a version folder of this name holds.
fn number_of(name: &str) -> Option<u64> {
    if !version_name(name) {
        return None;
    }
    name.split_once('-')?.1.parse().ok()
}

/// The versions the installation needs: those of its record and every one an
/// entry of the descriptor loads.
fn named(owned: &Path) -> io::Result<Vec<String>> {
    let missing = || io::Error::other("the installation cannot be read back");
    let record = paths::read(&owned.join("state/record"), TEXT)?.ok_or_else(missing)?;
    let record = Record::parse(&record)?;
    let descriptor = paths::read(&owned.join(EXT), TEXT)?.ok_or_else(missing)?;
    let descriptor = String::from_utf8(descriptor).map_err(|_| missing())?;
    let place = ["res://", OWNED, "/"].concat();
    let loaded = descriptor.split(&place).skip(1);
    let mut named: Vec<String> = loaded
        .filter_map(|rest| rest.split_once('/'))
        .map(|(version, _)| version.to_string())
        .collect();
    named.extend(record.other.map(|slot| slot.version));
    named.push(record.version);
    Ok(named)
}

/// The file at `path`, taken to be removed with what goes with it; nothing
/// while a program holds it: one that runs or has loaded it, which the system
/// lets nobody write, or one that does not share removing it. While the claim
/// stands nobody takes it: others may read and remove it, not load or write it.
fn claim(path: &Path) -> io::Result<Option<File>> {
    const READ_AND_WRITE_IT: u32 = 0x8000_0000 | 0x4000_0000;
    const REMOVE_IT: u32 = 0x0001_0000;
    /// Others may read and remove; none may write.
    const READ_AND_DELETE: u32 = 0x1 | 0x4;
    const SHARING_VIOLATION: i32 = 32;
    let mut options = OpenOptions::new();
    options
        .access_mode(READ_AND_WRITE_IT | REMOVE_IT)
        .share_mode(READ_AND_DELETE);
    match options.open(path) {
        Ok(open) => Ok(Some(open)),
        Err(error) if error.raw_os_error() == Some(SHARING_VIOLATION) => Ok(None),
        Err(error) => Err(paths::told(error, "claim", &[path])),
    }
}

/// Remove a version folder that holds only what Frameworks and the engine put
/// there; anything else keeps all of it. The library and what the engine made
/// of it are claimed first, so that nothing goes while a program holds one, and
/// the library is removed last, so that a removal cut short is taken up again.
fn remove(folder: &Path, number: u64) -> io::Result<()> {
    paths::ordinary(folder, true)?;
    let library = library_name(number);
    let mut made = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| paths::told(error, "list", &[folder]))? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            return Ok(());
        };
        let engines = engine_made(&name, &library);
        if !entry.file_type()?.is_file() || (name != library && !engines) {
            return Ok(());
        }
        if engines {
            made.push(entry.path());
        }
    }
    let path = folder.join(&library);
    let Some(claimed) = claim(&path)? else {
        return Ok(());
    };
    let mut held = Vec::with_capacity(made.len());
    for file in &made {
        let Some(claim) = claim(file)? else {
            return Ok(());
        };
        held.push(claim);
    }
    for file in &made {
        paths::remove_file(file)?;
    }
    drop(held);
    paths::remove_file(&path)?;
    // A claimed name may stay until the claim is closed.
    drop(claimed);
    fs::remove_dir(folder).map_err(|error| paths::told(error, "remove", &[folder]))
}
