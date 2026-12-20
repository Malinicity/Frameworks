//! What the scripts and the extensions of a project offer, asked of the engine
//! itself. Loading a project can run code of it, so this is done only when the
//! author asks for it.

use super::extract::{Found, project};
use super::{DAMAGED, FOLDER, ask, text};
use crate::environment::{Engine, Private, last_words};
use crate::json;
use crate::paths;
use crate::run::Failure;
use crate::store::StoreError;
use compiler::Fnv;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use visual::catalog::{Catalog, read, write};

const INSPECT: &str = include_str!("inspect.gd");
const EXTENSION: &str = "fwproject";
const SETTINGS: &str = "project.godot";
/// The way what a project says is read. Another one asks it again.
const PROJECT_READER: &str = "4";

/// The classes a project adds, with the scripts that could not be read.
#[derive(Clone, Debug)]
pub struct Scripts {
    pub catalog: Catalog,
    pub broken: Vec<String>,
}

/// The file that keeps what `project` offers.
fn place(root: &Path, project: &Path) -> PathBuf {
    let mut hash = Fnv::new();
    let whole = match fs::canonicalize(project) {
        Ok(whole) => whole,
        Err(_) => project.to_path_buf(),
    };
    hash.blob(whole.as_os_str().as_encoded_bytes());
    let name = [
        &hash.finish().to_string(),
        "-",
        PROJECT_READER,
        ".",
        EXTENSION,
    ]
    .concat();
    root.join(FOLDER).join(name)
}

/// What was known of `project` the last time it was asked.
pub fn stored_scripts(root: &Path, project: &Path) -> Option<Catalog> {
    read(&text(&place(root, project)).ok()?).ok()
}

/// Every name of the engine, for the engine to tell apart what the project
/// adds. The classes of `ours` are of the documents of the project.
fn names(catalog: &Catalog, ours: &[String]) -> String {
    let mut out = String::new();
    let owners = catalog.owners().iter().map(|owner| &*owner.name);
    for name in owners.chain(ours.iter().map(String::as_str)) {
        out.push_str(name);
        out.push('\n');
    }
    for domain in catalog.domains() {
        out.push_str("enum::");
        out.push_str(&domain.name);
        out.push('\n');
    }
    out
}

/// Load the scripts of `project` in the engine and keep what they declare.
/// `known` is what the engine offers without the project.
pub fn refresh_scripts(
    root: &Path,
    engine: Option<&Path>,
    (path, ours): (&Path, &[String]),
    known: &Catalog,
    cancel: &AtomicBool,
) -> Result<Scripts, StoreError> {
    if !path.join(SETTINGS).is_file() {
        return Err(StoreError::Refused(
            "the folder is not a project of the engine",
        ));
    }
    let engine = Engine::capture(engine, cancel)?;
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let private = Private::new(&folder)?;
    let dir = private.path();
    let (script, answer, list) = (
        dir.join("inspect.gd"),
        dir.join("found.json"),
        dir.join("known"),
    );
    fs::write(&script, INSPECT)?;
    fs::write(&list, names(known, ours))?;
    let spelled = |path: &Path| -> Result<String, StoreError> {
        let text = path.to_str().map(|text| text.replace('\\', "/"));
        text.ok_or(StoreError::Refused("a path the engine cannot be given"))
    };
    let (path_text, script, answer_text, list) = (
        spelled(path)?,
        spelled(&script)?,
        spelled(&answer)?,
        spelled(&list)?,
    );
    let args = [
        "--path",
        &path_text,
        "--script",
        &script,
        "--",
        &answer_text,
        &list,
    ];
    let said = ask(&engine, dir, &args, cancel)?;
    if !answer.is_file() {
        return Err(StoreError::Rejected(last_words(&said).to_owned()));
    }
    let found = text(&answer)?;
    let found = json::parse(&found).ok_or(DAMAGED)?;
    let Found { catalog, broken } = project(&found, known).ok_or(DAMAGED)?;
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Cancelled.into());
    }
    let fresh = dir.join("whole");
    fs::write(&fresh, write(&catalog))?;
    paths::rename(&fresh, &place(root, path))?;
    Ok(Scripts { catalog, broken })
}
