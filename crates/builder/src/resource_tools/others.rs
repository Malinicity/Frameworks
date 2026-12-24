//! The folders of a project that hold what others installed: add-ons and the framework. A
//! proposal writes and moves nothing there, whether the editor or an interface asked for it.

use std::fs;
use std::path::{Component, Path};

const THEIRS: [&str; 2] = ["addons", "frameworks"];

/// Whether `relative`, from the root of a project, is in such a folder, whatever its case.
pub fn installed_by_others(relative: &Path) -> bool {
    let first = relative.components().find_map(|part| match part {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    first.is_some_and(|first| THEIRS.iter().any(|one| first.eq_ignore_ascii_case(one)))
}

/// Refuse a change to `relative` of `project`, by the name given or the one the disk has, which
/// a short name is not.
pub(super) fn untouched(project: &Path, relative: &str) -> Result<(), String> {
    let root = fs::canonicalize(project).map_err(|error| error.to_string())?;
    let full = project.join(relative);
    let there = full
        .ancestors()
        .find_map(|held| fs::canonicalize(held).ok());
    let under = there
        .as_deref()
        .and_then(|there| there.strip_prefix(&root).ok());
    if installed_by_others(Path::new(relative)) || under.is_some_and(installed_by_others) {
        return Err([
            "A tool changes nothing in addons/ or frameworks/: res://",
            relative,
        ]
        .concat());
    }
    Ok(())
}
