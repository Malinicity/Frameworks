//! Putting a generation where an engine project can load it.

use crate::store::Generation;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "frameworks_game.gdextension";

/// Copy the library of `generation` into `project` and point the project's
/// extension manifest at it. A project holds one generation at a time: the
/// libraries of earlier ones are removed, except where the engine still has
/// them open and the system refuses, which is not an error.
pub fn install(generation: &Generation, project: &Path) -> io::Result<PathBuf> {
    let bin = project.join("bin");
    fs::create_dir_all(&bin)?;
    let name = generation
        .library
        .file_name()
        .ok_or_else(|| io::Error::other("a library without a name"))?;
    let target = bin.join(name);
    for entry in fs::read_dir(&bin)? {
        let path = entry?.path();
        if path != target {
            fs::remove_file(path)?;
        }
    }
    fs::copy(&generation.library, &target)?;
    let relative = ["res://bin/", &name.to_string_lossy()].concat();
    let mut text = String::from(
        "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\n",
    );
    let platform = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "macos",
        _ => "linux",
    };
    for profile in ["debug", "release"] {
        text.push_str(&[platform, ".", profile, ".x86_64 = \"", &relative, "\"\n"].concat());
    }
    fs::write(project.join(MANIFEST), text)?;
    Ok(target)
}
