//! Old version folders leave a project once it has a newer library: each is a
//! whole library with its symbols, and kept for ever they filled the disk.

use super::formats::Record;
use super::{EXT, OWNED, TEXT, owned_tree, version_name};
use crate::held;
use crate::manifest::library_name;
use crate::paths;
use crate::store::KEPT;
use std::fs;
use std::io::{self, Write};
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

/// The installation stands whatever happened here, so this is only told.
pub(super) fn tell(error: &io::Error) {
    let text = error.to_string();
    let line = [
        "frameworks: old libraries stay in the project: ",
        &text,
        "\n",
    ]
    .concat();
    // With no error stream there is nowhere left to say it.
    drop(io::stderr().write_all(line.as_bytes()));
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

/// Remove a version folder that holds only what Frameworks and the engine put
/// there; anything else keeps all of it. The library is claimed first, so that
/// nothing goes while a program holds it, and removed last, so that a removal
/// cut short is taken up again.
fn remove(folder: &Path, number: u64) -> io::Result<()> {
    paths::ordinary(folder, true)?;
    let library = library_name(number);
    // The copy the editor of Godot loads the library from.
    let copy = ["~", &library].concat();
    let mut copied = false;
    for entry in fs::read_dir(folder).map_err(|error| paths::told(error, "list", &[folder]))? {
        let entry = entry?;
        let name = entry.file_name();
        if !entry.file_type()?.is_file() || (name != *library && name != *copy) {
            return Ok(());
        }
        copied |= name == *copy;
    }
    let path = folder.join(&library);
    let claimed = held::claim(&path).map_err(|error| paths::told(error, "claim", &[&path]))?;
    let Some(_claimed) = claimed else {
        return Ok(());
    };
    if copied {
        paths::remove_file(&folder.join(copy))?;
    }
    paths::remove_file(&path)?;
    fs::remove_dir(folder).map_err(|error| paths::told(error, "remove", &[folder]))
}
