//! Starting the real engine on a project that holds a generated library.

use crate::support::{Made, Outcome};
use std::fs;
use std::path::{Path, PathBuf};

pub fn godot() -> Made<PathBuf> {
    let configured = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    Ok(PathBuf::from(configured))
}

/// Make `project` an engine project that loads the installed library and
/// runs `script` when started with `--script res://check.gd`.
pub fn prepare(project: &Path, script: &str) -> Outcome {
    fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nconfig/name=\"generated\"\n",
    )?;
    fs::create_dir_all(project.join(".godot"))?;
    fs::write(
        project.join(".godot/extension_list.cfg"),
        "res://frameworks_game.gdextension\n",
    )?;
    fs::write(project.join("check.gd"), script)?;
    Ok(())
}
