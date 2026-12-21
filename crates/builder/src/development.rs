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
/// The library is found by this variable first, then beside the running program, then under the
/// `development` folder of the Cargo target the program stands in.
const OVERRIDE: &str = "FRAMEWORKS_DEVELOPMENT_LIBRARY";
const REPAIR: &str = "the development library is missing: repair the installation";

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
}

impl Operation {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Contract => "contract",
            Self::Proof => "proof",
        }
    }
}

fn candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(path) = env::var_os(OVERRIDE) {
        found.push(PathBuf::from(path));
    }
    if let Ok(program) = env::current_exe() {
        if let Some(folder) = program.parent() {
            found.push(folder.join(LIBRARY));
        }
        for ancestor in program.ancestors().skip(1) {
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
    let engine = dir.join(".godot");
    std::fs::create_dir_all(&engine)?;
    std::fs::write(dir.join(LIBRARY), std::fs::read(library()?)?)?;
    std::fs::write(dir.join(DESCRIPTOR), DESCRIPTION)?;
    let list = engine.join("extension_list.cfg");
    let mut text = match std::fs::read_to_string(&list) {
        Ok(held) => held,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    for line in ["res://frameworks_development.gdextension"]
        .iter()
        .chain(others)
    {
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

/// The development library registered in a project that is not ours, for one run. What the
/// project held is put back when the run is over, and the files made for it are removed.
pub(crate) struct Registered {
    list: PathBuf,
    before: Option<Vec<u8>>,
    folder: PathBuf,
    released: bool,
}

/// The scene the engine is told to run, in place of the main scene of the project.
pub(crate) const SCENE_OF_RUN: &str = "res://.godot/frameworks/development/run.tscn";
const LISTED: &str = "res://.godot/frameworks/development/frameworks_development.gdextension";
const ENGINE_CACHE: &str = ".godot";

impl Registered {
    pub(crate) fn new(project: &Path) -> Result<Self, StoreError> {
        let cache = project.join(ENGINE_CACHE);
        let folder = cache.join("frameworks").join("development");
        std::fs::create_dir_all(&folder)?;
        let bytes = std::fs::read(library()?)?;
        std::fs::write(folder.join(LIBRARY), bytes)?;
        let place = |name: &str| ["res://.godot/frameworks/development/", name].concat();
        let descriptor = DESCRIPTION.replace("res://frameworks_development.dll", &place(LIBRARY));
        std::fs::write(folder.join(DESCRIPTOR), descriptor)?;
        std::fs::write(folder.join("run.tscn"), SCENE)?;
        let list = cache.join("extension_list.cfg");
        let before = match std::fs::read(&list) {
            Ok(held) => Some(held),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let mut text = match &before {
            Some(held) => held.clone(),
            None => Vec::new(),
        };
        if !text.is_empty() && !text.ends_with(b"\n") {
            text.push(b'\n');
        }
        text.extend_from_slice(LISTED.as_bytes());
        text.push(b'\n');
        std::fs::write(&list, text)?;
        Ok(Self {
            list,
            before,
            folder,
            released: false,
        })
    }

    /// Put the project back as it was.
    pub(crate) fn release(mut self) -> Result<(), StoreError> {
        self.released = true;
        self.restore().map_err(StoreError::Io)
    }

    fn restore(&self) -> std::io::Result<()> {
        match &self.before {
            Some(held) => std::fs::write(&self.list, held)?,
            None => std::fs::remove_file(&self.list)?,
        }
        std::fs::remove_dir_all(&self.folder)
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        if !self.released {
            self.released = self.restore().is_ok();
        }
    }
}
