//! Putting the tools of the Godot editor in a project.
//!
//! They live in a folder the engine neither scans nor exports: the plugin of
//! the project loads them when its author runs one. Each build has a folder of
//! its own, so an editor that has an earlier one open keeps it.

use super::HEADER;
use crate::manifest::hex;
use crate::paths;
use crate::store::Generation;
use compiler::{BoundaryType, Export, Fnv, Generated};
use std::fs;
use std::io;
use std::path::Path;

const OWNED: &str = "frameworks_tools";
const OWNER: &[u8] = b"Frameworks editor tools v1\n";
/// The descriptor in use, and then the class and the function of each tool.
const LIST: &str = "tools.txt";
const LIMIT: u64 = 1 << 20;

/// The functions of `generated` its user can run: those that take and give
/// nothing.
fn offered(generated: &Generated) -> impl Iterator<Item = String> {
    generated.api.iter().filter_map(|export| match export {
        Export::Method {
            class,
            name,
            args,
            result: BoundaryType::Unit,
            is_static: true,
        } if args.is_empty() => Some([class, " ", name, "\n"].concat()),
        _ => None,
    })
}

/// Make `project` offer the tools of `generation`, built from `generated`.
pub fn install_tools(
    generation: &Generation,
    generated: &Generated,
    project: &Path,
) -> io::Result<()> {
    if !generated.tools {
        return Err(io::Error::other("a game is not a tool of the editor"));
    }
    generation.verify()?;
    let project = super::anchor(project)?;
    paths::claim(&project.join(OWNED), "owner", OWNER, |staged| {
        paths::new_file(&staged.join(".gdignore"), b"")
    })?;
    let owned = project.join(OWNED);
    owner(&owned)?;
    let bytes = fs::read(generation.library())?;
    let mut sum = Fnv::new();
    sum.feed(&bytes);
    let held = &generation.manifest().library;
    if (bytes.len() as u64, sum.finish()) != (held.size, held.sum) {
        return Err(io::Error::other("the library changed while it was read"));
    }
    let version = [&hex(held.sum), "-", &generation.number().to_string()].concat();
    let library = [OWNED, "_", &generation.number().to_string(), ".dll"].concat();
    let descriptor = [OWNED, ".gdextension"].concat();
    let place = ["res://", OWNED, "/", &version, "/"].concat();
    if !paths::present(&owned.join(&version))? {
        // Whole or not there: a folder half written is never named.
        let staged = paths::sibling(&owned.join(&version))?;
        paths::create_dir(&staged)?;
        paths::new_file(&staged.join(&library), &bytes)?;
        let entry = ["windows.x86_64 = \"", &place, &library, "\"\n"].concat();
        let text = [HEADER, &entry].concat();
        paths::new_file(&staged.join(&descriptor), text.as_bytes())?;
        paths::rename(&staged, &owned.join(&version))?;
    }
    let mut list = [&place, &descriptor, "\n"].concat();
    list.extend(offered(generated));
    publish(&owned, &list)?;
    forget(&owned, &version);
    Ok(())
}

/// The project has no tools any more.
pub fn remove_tools(project: &Path) -> io::Result<()> {
    let owned = project.join(OWNED);
    if !paths::present(&owned)? {
        return Ok(());
    }
    owner(&owned)?;
    publish(&owned, "")?;
    forget(&owned, "");
    Ok(())
}

fn owner(owned: &Path) -> io::Result<()> {
    paths::ordinary(owned, true)?;
    if paths::read(&owned.join("owner"), LIMIT)?.as_deref() != Some(OWNER) {
        return Err(io::Error::other(
            "frameworks_tools was not made by Frameworks",
        ));
    }
    Ok(())
}

fn publish(owned: &Path, list: &str) -> io::Result<()> {
    let path = owned.join(LIST);
    let before = paths::read(&path, LIMIT)?;
    if before.as_deref() != Some(list.as_bytes()) {
        paths::replace(&path, owned, before.as_deref(), Some(list.as_bytes()))?;
    }
    Ok(())
}

/// Remove the builds that are not in use. One an editor has open stays until
/// the next time.
fn forget(owned: &Path, kept: &str) {
    let Ok(entries) = fs::read_dir(owned) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let old = name
            .to_str()
            .is_some_and(|name| name != kept && super::version_name(name));
        if old && paths::ordinary(&entry.path(), true).is_ok() {
            drop(fs::remove_dir_all(entry.path()));
        }
    }
}
