//! Starting the real engine on a project that holds a generated library.

use crate::support::{Made, Outcome};
use std::fs;
use std::path::{Path, PathBuf};

pub fn godot() -> Made<PathBuf> {
    let configured = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    Ok(PathBuf::from(configured))
}

/// Start from nothing: a project left by an earlier run is not reused.
pub fn clear(project: &Path) -> Outcome {
    let entries = match fs::read_dir(project) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    // What Cargo built in a store stays: compiling its dependencies again
    // costs minutes and proves nothing.
    for entry in entries {
        let entry = entry?;
        if entry.file_name() == "target" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Make `project` an engine project that loads the installed library and
/// runs `script` when started with `--script res://check.gd`.
pub fn prepare(project: &Path, script: &str) -> Outcome {
    fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nconfig/name=\"generated\"\n",
    )?;
    fs::write(project.join("check.gd"), script)?;
    Ok(())
}
