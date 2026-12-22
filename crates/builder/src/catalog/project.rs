//! The classes the extensions of a project add, asked of the engine itself.
//! Loading a library runs code of it, so this is done only when the author asks
//! for it.

use super::extensions;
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

const EXTENSION: &str = "fwproject";
const SETTINGS: &str = "project.godot";
/// The way what a project says is read. Another one asks it again.
const PROJECT_READER: &str = "8";
const INPUTS: &str = "inputs";

/// The classes a project adds, with what of them could not be read.
#[derive(Clone, Debug)]
pub struct ProjectClasses {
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
pub fn stored_classes(root: &Path, project: &Path) -> Option<Catalog> {
    let kept = place(root, project);
    let inputs = extensions::gather(project, &AtomicBool::new(false), &[]).ok()?;
    let told = text(&kept.with_extension(INPUTS)).ok()?;
    (told.trim() == inputs.digest().to_string()).then_some(())?;
    read(&text(&kept).ok()?).ok()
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

/// Load the extensions of `project` in the engine and keep the classes they
/// add. `known` is what the engine offers without the project.
pub fn refresh_classes(
    root: &Path,
    engine: Option<&Path>,
    (path, ours): (&Path, &[String]),
    known: &Catalog,
    cancel: &AtomicBool,
) -> Result<ProjectClasses, StoreError> {
    if !path.join(SETTINGS).is_file() {
        return Err(StoreError::Refused(
            "the folder is not a project of the engine",
        ));
    }
    crate::legacy::admit(path, cancel).map_err(StoreError::Rejected)?;
    let engine = Engine::capture(engine, cancel)?;
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let private = Private::new(&folder)?;
    let dir = private.path();
    let (answer, list) = (dir.join("found.json"), dir.join("known"));
    // The engine is given a project of its own, with the extensions of the real one and nothing
    // else: no autoload, plugin or main scene of the project runs to answer this.
    let inputs = extensions::gather(path, cancel, &[])?;
    let scratch = dir.join("project");
    fs::create_dir(&scratch)?;
    inputs.place(&scratch)?;
    crate::development::lay_out(&scratch, &inputs.descriptors())?;
    fs::write(&list, names(known, ours))?;
    let spelled = |path: &Path| -> Result<String, StoreError> {
        let text = path.to_str().map(|text| text.replace('\\', "/"));
        text.ok_or(StoreError::Refused("a path the engine cannot be given"))
    };
    let (path_text, answer_text, list) = (spelled(&scratch)?, spelled(&answer)?, spelled(&list)?);
    let args = ["--path", &path_text, "--", "catalog", &answer_text, &list];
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
    // The answer is kept only for the extensions it was asked with.
    if extensions::gather(path, cancel, &[])?.digest() != inputs.digest() {
        return Err(StoreError::Refused(
            "an extension of the project changed while it was being looked at",
        ));
    }
    let fresh = dir.join("whole");
    fs::write(&fresh, write(&catalog))?;
    let kept = place(root, path);
    let told = dir.join("told");
    fs::write(&told, inputs.digest().to_string())?;
    paths::rename(&fresh, &kept)?;
    paths::rename(&told, &kept.with_extension(INPUTS))?;
    Ok(ProjectClasses { catalog, broken })
}
