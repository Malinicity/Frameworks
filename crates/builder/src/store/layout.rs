//! What a generated crate may hold, where it goes and when it is ours.

use super::StoreError;
use crate::paths;
use compiler::Generated;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A name of a source: words, first not a digit.
pub(crate) fn named(stem: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let first = stem
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    first && stem.chars().all(word)
}

/// Whether `path` is one a generated crate may hold.
fn allowed(path: &str) -> bool {
    if path == "Cargo.toml" {
        return true;
    }
    path.strip_prefix("src/")
        .and_then(|name| name.strip_suffix(".rs"))
        .is_some_and(named)
}

/// Whether `path` is one a core that a generated crate links may hold: its
/// manifest, or a source of its `src` folder at any depth.
fn allowed_core(path: &str) -> bool {
    let Some((core, rest)) = path
        .strip_prefix("cores/")
        .and_then(|path| path.split_once('/'))
    else {
        return false;
    };
    if !named(core) {
        return false;
    }
    rest == "Cargo.toml"
        || rest
            .strip_prefix("src/")
            .and_then(|name| name.strip_suffix(".rs"))
            .is_some_and(|name| name.split('/').all(named))
}

/// Check the whole list before the first byte is written.
pub(super) fn validate(generated: &Generated) -> Result<(), StoreError> {
    let mut seen = BTreeSet::new();
    for file in &generated.files {
        if !allowed(&file.path) || paths::plain(Path::new(&file.path)).is_err() {
            return Err(StoreError::Refused("a generated file outside its crate"));
        }
        if !seen.insert(file.path.to_ascii_lowercase()) {
            return Err(StoreError::Refused("two generated files of one name"));
        }
    }
    for file in &generated.cores {
        if !allowed_core(&file.path) || paths::plain(Path::new(&file.path)).is_err() {
            return Err(StoreError::Refused("a core outside its place in the crate"));
        }
        if !seen.insert(file.path.to_ascii_lowercase()) {
            return Err(StoreError::Refused("two generated files of one name"));
        }
    }
    let complete = compiler::SOURCES
        .iter()
        .all(|wanted| generated.files.iter().any(|file| file.path == *wanted));
    if !complete {
        return Err(StoreError::Refused("a generated crate with files missing"));
    }
    Ok(())
}

/// A link where a directory or a file belongs is refused, never followed.
/// Returns whether anything is there.
pub(super) fn managed(path: &Path, directory: bool) -> Result<bool, StoreError> {
    if !paths::present(path)? {
        return Ok(false);
    }
    paths::ordinary(path, directory)
        .map_err(|_| StoreError::Refused("a link in the path of the generated crate"))?;
    Ok(true)
}

/// Whether `folder` holds nothing but files a generated crate has, and the
/// folders of its sources and of the cores it links.
fn tidy(folder: &Path, prefix: &str, files: &BTreeMap<&str, &str>) -> Result<bool, StoreError> {
    let mut clean = true;
    if !managed(folder, true)? {
        return Ok(clean);
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = [prefix, &entry.file_name().to_string_lossy()].concat();
        let ours = name == "src"
            || name == "cores"
            || name.starts_with("cores/")
            || name.starts_with("src/");
        if ours && entry.file_type()?.is_dir() {
            clean &= tidy(&entry.path(), &[&name, "/"].concat(), files)?;
            continue;
        }
        let folder = entry.file_type()?.is_dir();
        managed(&entry.path(), folder)?;
        // Where Cargo builds a crate it is run in by hand, as to test it: the editor
        // builds elsewhere and reads nothing there.
        if folder && name == "target" {
            continue;
        }
        clean &= name == "Cargo.lock" || (!folder && files.contains_key(name.as_str()));
    }
    Ok(clean)
}

/// Whether the crate at `directory` holds nothing but files a generated crate
/// has, and a lock this installation approves. One that has something else was
/// altered by someone, or written by another version of the installation.
pub(super) fn ours(directory: &Path, files: &BTreeMap<&str, &str>) -> Result<bool, StoreError> {
    let lock = directory.join("Cargo.lock");
    Ok(tidy(directory, "", files)?
        && (!managed(&lock, false)? || super::approved(&fs::read(&lock)?)))
}

/// Put `data` at `path`, unless it already holds it: staged in `scratch`, on the same
/// volume, then renamed over the name. Never removed and created again: where the profile
/// is a merged view of two folders, as the application data of a packaged app is, removing
/// a file shows the one under it, and no new file can take that name.
pub(super) fn put(path: &Path, scratch: &Path, data: &[u8]) -> Result<(), StoreError> {
    if managed(path, false)? && fs::read(path)? == data {
        return Ok(());
    }
    let name = path
        .file_name()
        .ok_or(StoreError::Refused("a generated file without a name"))?;
    let staged = paths::sibling(&scratch.join(name))?;
    paths::new_file(&staged, data)?;
    if let Err(error) = paths::rename(&staged, path) {
        if let Err(left) = paths::remove_file(&staged) {
            paths::tell("a staged crate file stays", &left);
        }
        return Err(error.into());
    }
    Ok(())
}

/// Remove what earlier builds left in `crates`: the crate folders that were set aside and
/// the files staged by a write that was interrupted. Only the build lock's holder calls
/// this. What cannot be removed stays and is told.
pub(super) fn sweep(crates: &Path) {
    let entries = match fs::read_dir(crates) {
        Ok(entries) => entries,
        Err(error) => return paths::tell("the set aside crates stay", &error),
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_str().is_some_and(paths::is_sibling) {
            continue;
        }
        let path = entry.path();
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        // A link is left alone: nothing of ours is one.
        let removed = paths::ordinary(&path, folder).and_then(|()| {
            if folder {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            }
        });
        if let Err(error) = removed {
            paths::tell("a set aside crate stays", &error);
        }
    }
}

/// Make the sources about to be built the newest files there are: Cargo tells
/// what it has built from what it has to build only by their age.
pub(super) fn freshen(directory: &Path, generated: &Generated) -> io::Result<()> {
    let now = SystemTime::now();
    for file in generated.files.iter().chain(&generated.cores) {
        let held = File::options()
            .write(true)
            .open(directory.join(&file.path))?;
        held.set_modified(now)?;
    }
    Ok(())
}

/// Where the file `name` of the crate at `directory` goes, with the folders
/// it needs made on the way.
pub(super) fn place(directory: &Path, name: &str) -> Result<PathBuf, StoreError> {
    let mut at = directory.to_path_buf();
    let mut parts = name.split('/').peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_some() {
            at = paths::descend(&at, part)?;
        } else {
            at.push(part);
        }
    }
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::{allowed, allowed_core, ours};
    use crate::store::APPROVED_LOCK;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;

    #[test]
    fn a_crate_with_the_lock_of_another_installation_is_not_ours()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/crate-lock");
        fs::create_dir_all(&folder)?;
        let lock = folder.join("Cargo.lock");
        fs::write(&lock, APPROVED_LOCK)?;
        assert!(ours(&folder, &BTreeMap::new())?);
        fs::write(&lock, "version = 4")?;
        assert!(!ours(&folder, &BTreeMap::new())?);
        fs::remove_file(&lock)?;
        assert!(ours(&folder, &BTreeMap::new())?);
        Ok(())
    }

    #[test]
    fn what_cargo_left_in_the_crate_does_not_stop_a_build() -> Result<(), Box<dyn std::error::Error>>
    {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/crate-leftover");
        fs::create_dir_all(folder.join("target/debug"))?;
        fs::write(folder.join("target/debug/a"), "built")?;
        assert!(ours(&folder, &BTreeMap::new())?);
        fs::create_dir_all(folder.join("other"))?;
        assert!(!ours(&folder, &BTreeMap::new())?);
        fs::remove_dir(folder.join("other"))?;
        Ok(())
    }

    #[test]
    fn a_file_that_cannot_be_replaced_is_left_as_it_was() -> Result<(), Box<dyn std::error::Error>>
    {
        let folder = fresh("crate-put")?;
        let file = folder.join("Cargo.toml");
        fs::write(&file, "old")?;
        // Nothing can be staged in a folder that is not there.
        assert!(super::put(&file, &folder.join("absent"), b"new").is_err());
        assert_eq!(fs::read_to_string(&file)?, "old");
        super::put(&file, &folder, b"new")?;
        assert_eq!(fs::read_to_string(&file)?, "new");
        assert_eq!(fs::read_dir(&folder)?.count(), 1);
        fs::remove_dir_all(&folder)?;
        Ok(())
    }

    #[test]
    fn what_earlier_builds_set_aside_is_removed() -> Result<(), Box<dyn std::error::Error>> {
        let crates = fresh("crate-sweep")?;
        for folder in [
            "debug",
            "debug.123.0.tmp/src",
            "release.7.21.tmp",
            "release.stale-1",
        ] {
            fs::create_dir_all(crates.join(folder))?;
        }
        fs::write(crates.join("debug.123.0.tmp/src/lib.rs"), "")?;
        fs::write(crates.join("Cargo.toml.123.1.tmp"), "")?;
        fs::write(crates.join("notes.tmp"), "")?;
        super::sweep(&crates);
        let mut left = Vec::new();
        for entry in fs::read_dir(&crates)? {
            left.push(entry?.file_name().to_string_lossy().into_owned());
        }
        left.sort();
        assert_eq!(left, ["debug", "notes.tmp", "release.stale-1"]);
        fs::remove_dir_all(&crates)?;
        Ok(())
    }

    /// An empty folder of this name under the build folder.
    fn fresh(name: &str) -> std::io::Result<std::path::PathBuf> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(name);
        match fs::remove_dir_all(&folder) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    #[test]
    fn a_core_may_hold_its_manifest_and_its_sources_only() {
        assert!(allowed_core("cores/gas_core/Cargo.toml"));
        assert!(allowed_core("cores/gas_core/src/lib.rs"));
        assert!(allowed_core("cores/gas_core/src/world/ability.rs"));
        for refused in [
            "cores/gas_core/build.rs",
            "cores/gas_core/src/../../Cargo.toml",
            "cores/../src/lib.rs",
            "cores/gas_core/src/world/.rs",
            "cores/gas_core/Cargo.lock",
            "cores//src/lib.rs",
            "src/lib.rs",
        ] {
            assert!(!allowed_core(refused), "{refused} was allowed");
        }
        assert!(!allowed("cores/gas_core/src/lib.rs"));
    }
}
