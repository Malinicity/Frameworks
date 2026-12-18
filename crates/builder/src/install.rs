//! Putting a generation where an engine project can load it.

use crate::store::Generation;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "frameworks_game.gdextension";

fn extension_text(relative: &str) -> String {
    let mut text = String::from(
        "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\n",
    );
    let platform = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "macos",
        _ => "linux",
    };
    for profile in ["debug", "release"] {
        text.push_str(&[platform, ".", profile, ".x86_64 = \"", relative, "\"\n"].concat());
    }
    text
}

/// Copy the library of `generation` into `project` and point the project's
/// extension manifest at it. A project holds one generation at a time.
///
/// The order is what makes a failure harmless: the generation is verified
/// first; its library is copied beside the target under a temporary name and
/// renamed into place; the extension manifest is replaced by a rename too; and
/// only then are the libraries of earlier generations removed, except where
/// the engine still has them open and the system refuses, which is not an
/// error. Until the manifest is replaced the project still names a library
/// that is still there.
pub fn install(generation: &Generation, project: &Path) -> io::Result<PathBuf> {
    generation.verify()?;
    let bin = project.join("bin");
    fs::create_dir_all(&bin)?;
    let name = generation
        .library
        .file_name()
        .ok_or_else(|| io::Error::other("a library without a name"))?;
    let target = bin.join(name);
    let mut staged = target.clone().into_os_string();
    staged.push(".tmp");
    let staged = PathBuf::from(staged);
    fs::copy(&generation.library, &staged)?;
    fs::rename(&staged, &target)?;
    let relative = ["res://bin/", &name.to_string_lossy()].concat();
    let text = project.join([MANIFEST, ".tmp"].concat());
    fs::write(&text, extension_text(&relative))?;
    fs::rename(&text, project.join(MANIFEST))?;
    for entry in fs::read_dir(&bin)? {
        let path = entry?.path();
        if path != target {
            match fs::remove_file(path) {
                Ok(()) => {}
                // Held open by the engine of a running game.
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(target)
}
