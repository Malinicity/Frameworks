//! The engine run that answers the tools: a temporary project with one scene whose only node is
//! `FrameworksRun`, the development library built beforehand, and the question as one word after
//! `--`. What a run needs is data in the project; what it found is data in the project too.
//! Nothing here is part of a game and none of it is distributed with one.

use crate::paths;
use crate::store::StoreError;
use std::env;
use std::path::{Path, PathBuf};

/// What names the development library in the temporary project.
const LIBRARY: &str = "frameworks_development.dll";
const DESCRIPTOR: &str = "frameworks_development.gdextension";
/// In development and tests the library is found by this variable first, then beside the running
/// program, then under the `development` folder of the Cargo target the program stands in; an
/// installed program looks only beside itself.
const OVERRIDE: &str = "FRAMEWORKS_DEVELOPMENT_LIBRARY";
const REPAIR: &str = if cfg!(debug_assertions) {
    "the development library is missing: build it with cargo xtask test or set FRAMEWORKS_DEVELOPMENT_LIBRARY"
} else {
    "the development library is missing: frameworks_development.dll must sit beside editor.exe; install the Frameworks package"
};

const SCENE: &str = concat!(
    "[gd_scene format=3]\n\n",
    "[node name=\"Run\" type=\"FrameworksRun\"]\n",
);
const DESCRIPTION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nwindows.debug.x86_64 = \"res://frameworks_development.dll\"\nwindows.release.x86_64 = \"res://frameworks_development.dll\"\n";
pub(crate) const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Frameworks run\"\nrun/main_scene=\"res://run.tscn\"\n";

/// The operations the development node knows. A word that is not here is not sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Operation {
    Contract,
    Proof,
    Tool,
}

impl Operation {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Contract => "contract",
            Self::Proof => "proof",
            Self::Tool => "tool",
        }
    }
}

fn candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    // The variable and the folders of a build tree are for development and tests: an installed
    // program looks beside itself and nowhere else, and never in a project.
    if cfg!(debug_assertions)
        && let Some(path) = env::var_os(OVERRIDE)
    {
        found.push(PathBuf::from(path));
    }
    if let Ok(program) = env::current_exe() {
        if let Some(folder) = program.parent() {
            found.push(folder.join(LIBRARY));
        }
        for ancestor in program
            .ancestors()
            .skip(1)
            .filter(|_| cfg!(debug_assertions))
        {
            for profile in ["debug", "release"] {
                found.push(
                    ancestor
                        .join("development")
                        .join(profile)
                        .join("frameworks.dll"),
                );
            }
        }
    }
    found
}

/// The development library built for this program, or the order to repair the installation.
pub(crate) fn library() -> Result<PathBuf, StoreError> {
    candidates()
        .into_iter()
        .find(|path| path.is_file())
        .ok_or(StoreError::Refused(REPAIR))
}

/// Put the development library in `dir` and register it there, with `others` after it. What the
/// list already held is kept.
pub fn add_development(dir: &Path, others: &[&str]) -> Result<(), StoreError> {
    std::fs::write(dir.join(LIBRARY), std::fs::read(library()?)?)?;
    std::fs::write(dir.join(DESCRIPTOR), DESCRIPTION)?;
    let lines = ["res://frameworks_development.gdextension"];
    register(dir, &[&lines[..], others].concat())
}

/// Name libraries in the list the engine reads at startup, so that it loads them from the first
/// start: a library the engine finds while it imports is loaded unevenly. What the list held is
/// kept.
pub(crate) fn register(dir: &Path, wanted: &[&str]) -> Result<(), StoreError> {
    let engine = dir.join(".godot");
    std::fs::create_dir_all(&engine)?;
    let list = engine.join("extension_list.cfg");
    let mut text = match std::fs::read_to_string(&list) {
        Ok(held) => held,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    for line in wanted {
        if !text.lines().any(|held| held.trim() == *line) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(line);
            text.push('\n');
        }
    }
    std::fs::write(&list, text)?;
    Ok(())
}

/// Put what a run needs in `scratch`: the library and its descriptor, the scene and the project
/// that opens it.
pub(crate) fn lay_out(scratch: &Path, others: &[&str]) -> Result<(), StoreError> {
    paths::new_file(&scratch.join("project.godot"), PROJECT.as_bytes())?;
    paths::new_file(&scratch.join("run.tscn"), SCENE.as_bytes())?;
    add_development(scratch, others)
}

/// The arguments that start the engine on a laid-out project and ask `operation`.
pub(crate) fn arguments(scratch: &Path, operation: Operation) -> Vec<std::ffi::OsString> {
    vec![
        "--headless".into(),
        "--path".into(),
        scratch.into(),
        "--".into(),
        operation.word().into(),
    ]
}
