//! The folder that earlier versions kept in a project for its tools. Nothing of the tools is put
//! in a project any more: they run in a temporary one, so what remains here is the removal of
//! what an older version made.

use crate::paths;
use std::fs;
use std::io;
use std::path::Path;

const OWNED: &str = "frameworks_tools";
const OWNER: &[u8] = b"Frameworks editor tools v1\n";
const LIMIT: u64 = 1 << 20;

/// Whether `project` holds the folder an older version made for its tools, and Frameworks made it.
pub fn has_legacy_tools(project: &Path) -> io::Result<bool> {
    let owned = project.join(OWNED);
    if !paths::present(&owned)? {
        return Ok(false);
    }
    paths::ordinary(&owned, true)?;
    if paths::read(&owned.join("owner"), LIMIT)?.as_deref() != Some(OWNER) {
        return Err(io::Error::other(
            "frameworks_tools was not made by Frameworks",
        ));
    }
    Ok(true)
}

/// What the folder of tools holds, as paths under the project.
#[derive(Debug, Default)]
pub(crate) struct Folder {
    /// The files an older version wrote there.
    pub files: Vec<String>,
    /// Its folders, the deepest first.
    pub folders: Vec<String>,
    /// What an older version did not write.
    pub others: Vec<String>,
}

/// What is in the folder of tools, or nothing when there is none.
pub(crate) fn inventory(project: &Path) -> io::Result<Option<Folder>> {
    let owned = project.join(OWNED);
    if !paths::present(&owned)? {
        return Ok(None);
    }
    let mut found = Folder::default();
    let marked = paths::ordinary(&owned, true).is_ok()
        && paths::read(&owned.join("owner"), LIMIT)?.as_deref() == Some(OWNER);
    if !marked {
        found.others.push(OWNED.to_owned());
        return Ok(Some(found));
    }
    for entry in fs::read_dir(&owned)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let place = [OWNED, "/", &name].concat();
        let kind = entry.file_type()?;
        let recognized = match name.as_str() {
            "owner" | "tools.txt" => kind.is_file(),
            ".gdignore" => kind.is_file() && entry.metadata()?.len() == 0,
            _ => false,
        };
        if recognized {
            found.files.push(place);
        } else if kind.is_dir()
            && super::version_name(&name)
            && paths::ordinary(&entry.path(), true).is_ok()
        {
            version(&entry.path(), &name, &place, &mut found)?;
        } else {
            found.others.push(place);
        }
    }
    found.files.sort_unstable();
    found.folders.sort_unstable();
    found.folders.push(OWNED.to_owned());
    found.others.sort_unstable();
    Ok(Some(found))
}

/// One build of the tools: its library and its descriptor.
fn version(folder: &Path, name: &str, place: &str, found: &mut Folder) -> io::Result<()> {
    let number = name.split_once('-').map_or("", |(_, number)| number);
    let library = [OWNED, "_", number, ".dll"].concat();
    let descriptor = [OWNED, ".gdextension"].concat();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let file = entry.file_name().to_string_lossy().into_owned();
        let held = [place, "/", &file].concat();
        if entry.file_type()?.is_file() && (file == library || file == descriptor) {
            found.files.push(held);
        } else {
            found.others.push(held);
        }
    }
    found.folders.push(place.to_owned());
    Ok(())
}

/// Whether `entry` of the engine's list of extensions is one an older version wrote.
pub(crate) fn legacy_entry(entry: &str) -> bool {
    const DEVELOPMENT: &str =
        "res://.godot/frameworks/development/frameworks_development.gdextension";
    entry == DEVELOPMENT
        || entry
            .strip_prefix("res://frameworks_tools/")
            .and_then(|rest| rest.strip_suffix("/frameworks_tools.gdextension"))
            .is_some_and(super::version_name)
}

/// Remove what an older version made for the tools: the files it wrote, one by one, and the
/// folders they leave empty. Anything else keeps the whole folder where it is.
pub fn remove_legacy_tools(project: &Path) -> io::Result<()> {
    let Some(found) = inventory(project)? else {
        return Ok(());
    };
    if !found.others.is_empty() {
        return Err(io::Error::other(
            [
                "frameworks_tools holds what Frameworks did not write: ",
                &found.others.join(", "),
            ]
            .concat(),
        ));
    }
    for file in &found.files {
        paths::remove_file(&project.join(file))?;
    }
    for folder in &found.folders {
        fs::remove_dir(project.join(folder))?;
    }
    Ok(())
}
