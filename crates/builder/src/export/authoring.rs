//! What a project is authored with, which no game carries.

use super::{ExportError, refused};
use crate::project::Preset;
use std::fs;
use std::io;
use std::path::Path;

/// The extension of the manifest that makes a project one of Frameworks.
const MANIFEST: &str = "fwks";
/// The extensions of the manifest and of the documents.
const AUTHORED: [&str; 2] = [MANIFEST, "fwdoc"];
/// The report an adoption leaves in a project.
const REPORT: &str = "frameworks_migration.md";

/// Whether a file of this name, in lower case, is one of authoring.
pub(super) fn authored(lower: &str) -> bool {
    let kind = lower.rsplit_once('.').map(|(_, kind)| kind);
    lower == REPORT || kind.is_some_and(|kind| AUTHORED.contains(&kind))
}

/// Whether `pattern`, as the engine matches it, takes no file of authoring. Its `*` crosses
/// folders, so only a literal extension bounds what it takes.
fn narrow(pattern: &str) -> bool {
    let lower = pattern.to_lowercase();
    let Some((_, kind)) = lower.rsplit_once('.') else {
        return false;
    };
    if kind.is_empty() || kind.contains(['*', '?', '/']) || AUTHORED.contains(&kind) {
        return false;
    }
    // The report shares its extension, so such a file is named whole.
    let name = lower.rsplit_once('/').map_or(&*lower, |(_, name)| name);
    kind != "md" || !(name.contains(['*', '?']) || name == REPORT)
}

/// Whether the root of the project holds a manifest.
fn native(project: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(project)? {
        let path = entry?.path();
        let kind = path.extension();
        if kind.is_some_and(|kind| kind.eq_ignore_ascii_case(MANIFEST)) && path.is_file() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Refuse, in a project with a manifest, a preset whose include filter could pack authoring
/// files. An exclude filter is not trusted to take them out again, and the preset stays as its
/// author left it.
pub(super) fn admit(project: &Path, preset: &Preset) -> Result<(), ExportError> {
    let mut patterns = preset.include_filter.split(',').map(str::trim);
    let Some(pattern) = patterns.find(|held| !held.is_empty() && !narrow(held)) else {
        return Ok(());
    };
    if !native(project)? {
        return Ok(());
    }
    Err(refused(&[
        "The preset ",
        &preset.name,
        " includes ",
        pattern,
        ", which could pack authoring files into the game. Narrow its include filter to \
         explicit extensions, such as *.csv, in Godot, in Project > Export.",
    ]))
}
