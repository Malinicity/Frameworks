//! Emptying a folder of an earlier run while keeping what Cargo compiled in it.

use crate::support::Outcome;
use std::fs;
use std::path::Path;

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
