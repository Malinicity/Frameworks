//! Putting a generation where an engine project can load it.
//!
//! Everything written lives in one directory of the project that carries an
//! ownership marker, plus one line of the engine's extension list. Nothing
//! else in the project is read for its content, changed or removed.

mod formats;
mod transaction;

use crate::manifest::hex;
use crate::paths;
use crate::store::Generation;
use compiler::Fnv;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

pub(crate) use transaction::Step;

/// How the engine names the extension this installs.
pub const RESOURCE: &str = "res://frameworks_generated/frameworks_game.gdextension";

pub(crate) const OWNED: &str = "frameworks_generated";
pub(crate) const EXT: &str = "frameworks_game.gdextension";
const OWNER: &[u8] = b"Frameworks native install v1\n";
/// What earlier versions left at the root of a project.
const LEGACY: &str = "frameworks_game.gdextension";
const SANDBOX: &str = "frameworks.sandbox";
const SANDBOX_OWNER: &[u8] = b"Frameworks sandbox v1\n";
/// The largest text file the installer reads or writes.
const TEXT: u64 = 1 << 20;

pub(crate) fn extension_text(version: &str, library: &str) -> String {
    let relative = ["res://", OWNED, "/", version, "/", library].concat();
    let mut text = String::from(
        "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\n",
    );
    for profile in ["debug", "release"] {
        text.push_str(&["windows.", profile, ".x86_64 = \"", &relative, "\"\n"].concat());
    }
    text
}

/// The extension list with this extension registered once, every other byte
/// and the line ending convention of the file kept.
fn registered(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let held = std::str::from_utf8(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid extension list"))?;
    let lines = held.trim_start_matches('\u{feff}').lines().map(str::trim);
    let mut count = 0;
    for line in lines {
        if line.eq_ignore_ascii_case("res://frameworks_game.gdextension") {
            return Err(io::Error::other("legacy Frameworks registration"));
        }
        if line.eq_ignore_ascii_case(RESOURCE) {
            if line != RESOURCE {
                return Err(io::Error::other("conflicting extension path"));
            }
            count += 1;
        }
    }
    if count > 1 {
        return Err(io::Error::other("duplicate extension registration"));
    }
    let mut out = bytes.to_vec();
    if count == 0 {
        let eol: &[u8] = if held.contains("\r\n") {
            b"\r\n"
        } else {
            b"\n"
        };
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(eol);
        }
        out.extend_from_slice(RESOURCE.as_bytes());
        out.extend_from_slice(eol);
    }
    Ok(out)
}

/// The names of the root that this installer or the engine may have made.
fn recognized(name: &str, directory: bool) -> bool {
    if directory {
        return name == "state" || version_name(name);
    }
    name == "owner" || name == EXT || name == [EXT, ".uid"].concat()
}

/// A version directory: sixteen hex digits of the library, `-`, its number.
fn version_name(name: &str) -> bool {
    name.split_once('-').is_some_and(|(sum, number)| {
        sum.len() == 16
            && sum.chars().all(|c| c.is_ascii_hexdigit())
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
    })
}

/// The project directory in one spelling, which every path below is made of.
fn anchor(project: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(project)?;
    let held = fs::canonicalize(project)?;
    paths::ordinary(&held, true)?;
    Ok(held)
}

fn legacy(project: &Path) -> io::Result<()> {
    let old = project.join(LEGACY);
    if paths::present(&old)? {
        return Err(io::Error::other(
            [
                "an earlier Frameworks installation is in the way; remove it yourself first: ",
                &old.to_string_lossy(),
            ]
            .concat(),
        ));
    }
    Ok(())
}

/// The directory is this installer's own, and holds nothing it does not know.
fn owned_tree(project: &Path) -> io::Result<PathBuf> {
    let owned = project.join(OWNED);
    paths::ordinary(&owned, true)?;
    if paths::read(&owned.join("owner"), TEXT)?.as_deref() != Some(OWNER) {
        return Err(io::Error::other(
            "frameworks_generated was not made by Frameworks",
        ));
    }
    for entry in fs::read_dir(&owned)? {
        let entry = entry?;
        let name = entry.file_name();
        let directory = entry.file_type()?.is_dir();
        if !name
            .to_str()
            .is_some_and(|name| recognized(name, directory))
        {
            return Err(io::Error::other(
                [
                    "an unknown entry in frameworks_generated: ",
                    &name.to_string_lossy(),
                ]
                .concat(),
            ));
        }
        paths::ordinary(&entry.path(), directory)?;
    }
    paths::ordinary(&owned.join("state"), true)?;
    Ok(owned)
}

/// Write `files` into the directory `dir`, which this program made for itself
/// or makes now. A directory it did not make is refused.
pub fn sandbox(dir: &Path, files: &[(&str, &str)]) -> io::Result<()> {
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent)?;
    }
    paths::claim(dir, SANDBOX, SANDBOX_OWNER, |_| Ok(()))?;
    paths::ordinary(dir, true)?;
    if paths::read(&dir.join(SANDBOX), TEXT)?.as_deref() != Some(SANDBOX_OWNER) {
        return Err(io::Error::other(
            "the sandbox folder was not made by Frameworks",
        ));
    }
    for (name, text) in files {
        paths::plain(Path::new(name))?;
        let path = dir.join(name);
        let held = paths::read(&path, TEXT)?;
        if held.as_deref() != Some(text.as_bytes()) {
            paths::replace(&path, dir, held.as_deref(), Some(text.as_bytes()))?;
        }
    }
    Ok(())
}

/// Copy the library of `generation` into `project` and point the project's
/// extension at it, as one recoverable change. Returns the installed library.
///
/// The library goes into a directory of its own named by its content, so an
/// engine that has an earlier one open keeps it. A project the installer did
/// not set up, or that someone else changed, is refused and left as it was.
pub fn install(generation: &Generation, project: &Path) -> io::Result<PathBuf> {
    install_with(generation, project, &|_| Ok(()))
}

/// [`install`], told after each publication; a failure returned there stops
/// at once, as a crash would, leaving recovery to the next call.
pub(crate) fn install_with(
    generation: &Generation,
    project: &Path,
    after: &dyn Fn(Step) -> io::Result<()>,
) -> io::Result<PathBuf> {
    generation.verify()?;
    let number = generation.number();
    let held = &generation.manifest().library;
    let library = held.name.clone();
    // What is copied is checked against what was verified.
    let bytes = fs::read(generation.library())?;
    let mut sum = Fnv::new();
    sum.feed(&bytes);
    if (bytes.len() as u64, sum.finish()) != (held.size, held.sum) {
        return Err(io::Error::other("the library changed while it was read"));
    }
    let record = formats::Record {
        version: [&hex(held.sum), "-", &number.to_string()].concat(),
        number,
        identity: generation.identity().to_string(),
        size: held.size,
        sum: held.sum,
    };

    let given = project;
    let project = anchor(project)?;
    legacy(&project)?;
    let engine = project.join(".godot");
    if paths::present(&engine)? {
        paths::ordinary(&engine, true)?;
    }
    let list = engine.join("extension_list.cfg");
    let held = paths::read(&list, TEXT)?;
    let wanted = registered(listed(&held))?;
    if !paths::present(&project.join(OWNED))? && held.as_deref() == Some(wanted.as_slice()) {
        return Err(io::Error::other(
            "the extension list names a Frameworks extension that is not installed",
        ));
    }

    paths::claim(&project.join(OWNED), "owner", OWNER, |staged| {
        let state = paths::descend(staged, "state")?;
        paths::new_file(&state.join(".gdignore"), b"")
    })?;
    let owned = owned_tree(&project)?;
    let state = owned.join("state");
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(state.join("lock"))?;
    lock.lock()?;
    let engine = paths::descend(&project, ".godot")?;
    let target = transaction::Target {
        descriptor: owned.join(EXT),
        list: engine.join("extension_list.cfg"),
        record: state.join("record"),
        journal: state.join("journal"),
        owned: owned.clone(),
    };
    target.recover()?;
    target.publish(&record, &library, &bytes, after)?;
    // Spelled from the path the caller gave, without the canonical prefix.
    Ok(given.join(OWNED).join(&record.version).join(library))
}

/// The text of a list that may not be there.
fn listed(held: &Option<Vec<u8>>) -> &[u8] {
    match held {
        Some(text) => text,
        None => &[],
    }
}

#[cfg(test)]
mod tests;
