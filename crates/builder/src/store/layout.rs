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
