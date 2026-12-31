//! Putting a generation where an engine project can load it.
//!
//! Everything written lives in one directory of the project that carries an
//! ownership marker, plus one line of the engine's extension list. An editor
//! run also reads project.godot to identify the selected game.

mod formats;
mod list;
mod prune;
mod transaction;

use crate::manifest::hex;
use crate::paths;
use crate::store::Generation;
use compiler::{Contract, Fnv};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod project;
mod tools;
pub use project::{Installed, Project};
pub use tools::{has_legacy_tools, remove_legacy_tools};
pub(crate) use tools::{inventory, legacy_entry};
pub(crate) use transaction::Step;

/// How the engine names the extension this installs.
pub const RESOURCE: &str = "res://frameworks_generated/frameworks_game.gdextension";
/// What an installation says while another session holds the project.
pub const OWNED_ELSEWHERE: &str = "another session owns this project";

pub(crate) const OWNED: &str = "frameworks_generated";
pub(crate) const EXT: &str = "frameworks_game.gdextension";
const OWNER: &[u8] = b"Frameworks native install v1\n";
/// What earlier versions left at the root of a project.
const LEGACY: &str = "frameworks_game.gdextension";
const SANDBOX: &str = "frameworks.sandbox";
const SANDBOX_OWNER: &[u8] = b"Frameworks sandbox v1\n";
/// What the installed library offers, in the folder of its state.
const CONTRACT: &str = "contract";
const CONTRACTS: u64 = 16 << 20;
/// The largest text file the installer reads or writes.
const TEXT: u64 = 1 << 20;

const HEADER: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\n";

/// One entry of the descriptor: the library of `version` for `features` on
/// `system`.
fn entry(system: &str, features: &str, version: &str, library: &str) -> String {
    let relative = ["res://", OWNED, "/", version, "/", library].concat();
    [system, ".", features, ".x86_64 = \"", &relative, "\"\n"].concat()
}

/// A descriptor that names one library for both profiles: what the probe loads
/// and what installations recorded without a profile hold.
pub(crate) fn extension_text(version: &str, library: &str) -> String {
    let mut text = String::from(HEADER);
    for profile in ["debug", "release"] {
        text.push_str(&entry("windows", profile, version, library));
    }
    text
}

/// The extension list with this extension registered once, every other byte
/// and the line ending convention of the file kept.
fn registered(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let bytes = registration(bytes)?;
    if bytes.len() as u64 > TEXT {
        return Err(io::Error::other(
            "the registered extension list exceeds 1 MiB",
        ));
    }
    Ok(bytes)
}

fn registration(bytes: &[u8]) -> io::Result<Vec<u8>> {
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

/// Whether the editor of Godot writes a file of this name beside `library` when
/// it loads it: the copy it loads and, for a library with symbols, their copy
/// under the first free of a thousand names (`open_dynamic_library` and
/// `copy_and_rename_pdb` of 4.8-stable).
fn engine_made(name: &str, library: &str) -> bool {
    let Some(rest) = name.strip_prefix('~') else {
        return false;
    };
    if rest == library {
        return true;
    }
    library
        .strip_suffix(".dll")
        .and_then(|stem| rest.strip_prefix(stem))
        .and_then(|rest| rest.strip_prefix('_'))
        .and_then(|rest| rest.strip_suffix(".pdb"))
        .is_some_and(|turn| {
            let number = turn.parse::<u16>();
            number.is_ok_and(|number| number < 1000 && number.to_string() == turn)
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

/// Remove a folder [`sandbox`] made, and only one it made.
pub fn discard(dir: &Path) -> io::Result<()> {
    if !dir.try_exists()? {
        return Ok(());
    }
    paths::ordinary(dir, true)?;
    if paths::read(&dir.join(SANDBOX), TEXT)?.as_deref() != Some(SANDBOX_OWNER) {
        return Err(io::Error::other(
            "the sandbox folder was not made by Frameworks",
        ));
    }
    fs::remove_dir_all(dir)
}

/// Copy the library of `generation` into `project` and point the project's
/// extension at it, as one recoverable change. Returns the installed library.
///
/// The library goes into a directory of its own named by its content, so an
/// engine that has an earlier one open keeps it; older ones that nothing names
/// are then removed. A project the installer did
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
    let ready = publish_locked(generation, project, None, after)?;
    Ok(ready.library)
}

/// Own requires an existing pinned project. Sandbox has already been prepared.
pub fn install_for_run(
    generation: &Generation,
    project: &Path,
    own: Option<&Project>,
    contract: &Contract,
) -> io::Result<Installed> {
    if own.is_some_and(|held| held.dir() != project) {
        return Err(io::Error::other("a different project was requested"));
    }
    if own.is_none() {
        paths::ordinary(project, true)?;
        if paths::read(&project.join(SANDBOX), TEXT)?.as_deref() != Some(SANDBOX_OWNER) {
            return Err(io::Error::other("an unowned sandbox cannot be launched"));
        }
    }
    let own = own.map(Project::settled).transpose()?;
    let installed = publish_locked(generation, project, own.as_ref(), &|_| Ok(()))?;
    // A stop before this leaves what the library before it offered, which
    // is compared again: nothing uses it any more.
    let state = project.join(OWNED).join("state");
    let held = paths::read(&state.join(CONTRACT), CONTRACTS)?;
    let text = contract.text();
    if held.as_deref() != Some(text.as_bytes()) {
        let path = state.join(CONTRACT);
        paths::replace(&path, &state, held.as_deref(), Some(text.as_bytes()))?;
    }
    Ok(installed)
}

/// What the library installed in `project` offers to its scenes, when one is
/// and says so.
pub fn published(project: &Path) -> io::Result<Option<Contract>> {
    let path = project.join(OWNED).join("state").join(CONTRACT);
    if !paths::present(&project.join(OWNED))? {
        return Ok(None);
    }
    let held = paths::read(&path, CONTRACTS)?;
    let text = held.and_then(|bytes| String::from_utf8(bytes).ok());
    Ok(text.and_then(|text| Contract::parse(&text)))
}

fn publish_locked(
    generation: &Generation,
    project: &Path,
    own: Option<&Project>,
    after: &dyn Fn(Step) -> io::Result<()>,
) -> io::Result<Installed> {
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
    let manifest = generation.manifest();
    let mut record = formats::Record {
        version: [&hex(held.sum), "-", &number.to_string()].concat(),
        number,
        identity: generation.identity().to_string(),
        size: held.size,
        sum: held.sum,
        origin: Some(formats::Origin {
            profile: generation.profile(),
            // One that does not say what it was made from is its own.
            sources: match &manifest.sources {
                Some(sources) => sources.clone(),
                None => manifest.identity.clone(),
            },
        }),
        other: None,
    };

    let given = project;
    let guard = own.map(Project::pin).transpose()?;
    let project = match own {
        Some(selected) => selected.dir().to_path_buf(),
        None => anchor(project)?,
    };
    legacy(&project)?;
    let engine = project.join(".godot");
    if paths::present(&engine)? {
        paths::ordinary(&engine, true)?;
    }
    let list = engine.join("extension_list.cfg");
    if !paths::present(&project.join(OWNED))? {
        let held = paths::read(&list, TEXT)?;
        let wanted = registered(listed(&held))?;
        if held.as_deref() == Some(wanted.as_slice()) {
            return Err(io::Error::other(
                "the extension list names a Frameworks extension that is not installed",
            ));
        }
    }

    paths::claim(&project.join(OWNED), "owner", OWNER, |staged| {
        let state = paths::descend(staged, "state")?;
        paths::new_file(&state.join(".gdignore"), b"")
    })?;
    let owned = owned_tree(&project)?;
    let state = owned.join("state");
    let lock = crate::store::lock_file(state.join("lock"))?;
    lock.try_lock().map_err(|err| match err {
        fs::TryLockError::WouldBlock => io::Error::other(OWNED_ELSEWHERE),
        fs::TryLockError::Error(error) => error,
    })?;
    let engine = paths::descend(&project, ".godot")?;
    let target = transaction::Target {
        descriptor: owned.join(EXT),
        list: engine.join("extension_list.cfg"),
        record: state.join("record"),
        journal: state.join("journal"),
        owned: owned.clone(),
    };
    target.recover()?;
    // A legacy interruption could leave the original directory empty and its
    // complete DLL in state. Never adopt or remove that empty directory.
    let previous = owned.join(&record.version);
    if paths::present(&previous)? {
        paths::ordinary(&previous, true)?;
        if fs::read_dir(&previous)?.next().is_none()
            && paths::read(&state.join(&library), record.size)?.as_deref() == Some(bytes.as_slice())
        {
            record.version = [&hex(held.sum), "-0", &number.to_string()].concat();
        }
    }
    // The engine keeps the scenes it converted for an export, and does not see
    // that another library changes what they hold.
    let converted = engine.join("exported");
    if paths::present(&converted)? {
        paths::ordinary(&converted, true)?;
        fs::remove_dir_all(&converted)?;
    }
    target.publish(&mut record, &library, &bytes, after)?;
    // Nothing kept the selected project as it was while its files were written.
    drop(own.map(Project::pin).transpose()?);
    // The installation is made: what could not be removed changes nothing of it.
    if let Err(error) = prune::prune(&project) {
        paths::tell("old libraries stay in the project", &error);
    }
    // Spelled from the path the caller gave, without the canonical prefix.
    Ok(Installed {
        descriptor: record.descriptor().into_bytes(),
        library: given.join(OWNED).join(&record.version).join(library),
        _lock: lock,
        project: own.cloned(),
        _guard: guard,
        size: record.size,
        sum: record.sum,
    })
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
