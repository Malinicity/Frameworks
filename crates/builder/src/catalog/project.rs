//! The classes the extensions of a project add, asked of the engine itself.
//! Loading a library runs code of it, so this is done only when the author asks
//! for it. What the manifests of its extensions say is checked and added here.

use super::extensions;
use super::extract::{Found, project};
use super::manifest::{self, Manifests};
use super::{BINDING, DAMAGED, FOLDER, ask, refresh, stored, text};
use crate::environment::{Engine, Private, last_words};
use crate::json;
use crate::paths;
use crate::run::{Answer, Failure};
use crate::store::StoreError;
use compiler::Fnv;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use visual::catalog::{Catalog, READER, read, write};

#[cfg(test)]
mod tests;

const EXTENSION: &str = "fwproject";
const SETTINGS: &str = "project.godot";
/// The way what a project says is read and kept. Another one asks it again.
const PROJECT_READER: &str = "11";
/// How the first line of what is kept starts.
const HEAD: &str = "frameworks-project";
/// What the engine side prints once it has written its answer.
const MARKER: &str = "FRAMEWORKS_CATALOG_PASS";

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

/// What an answer is good for: this reader, this engine and binding, these extensions, their
/// manifests and the native code of the cores, whose library is not among the inputs.
fn identity(engine: &str, inputs: u64, manifests: u64) -> String {
    let (inputs, manifests) = (inputs.to_string(), manifests.to_string());
    let cores = compiler::cores_digest().to_string();
    [
        HEAD,
        PROJECT_READER,
        engine,
        BINDING,
        READER,
        inputs.as_str(),
        manifests.as_str(),
        cores.as_str(),
    ]
    .join(" ")
}

/// What is kept: what it is good for, the names of the manifests read and the classes, in one
/// text.
fn entry(identity: &str, manifests: &[&str], catalog: &Catalog) -> String {
    [identity, "\n", &manifests.join("\t"), "\n", &write(catalog)].concat()
}

/// The classes `held` keeps, when they are good for `identity`.
fn opened(held: &str, identity: &str) -> Option<Catalog> {
    let (head, rest) = held.split_once('\n')?;
    (head == identity).then_some(())?;
    let (_, body) = rest.split_once('\n')?;
    read(body).ok()
}

/// Put `held` in the place `kept`, whole or not at all. `dir` is a folder of this writer alone.
fn publish(dir: &Path, kept: &Path, held: &str, cancel: &AtomicBool) -> Result<(), StoreError> {
    let fresh = dir.join("whole");
    fs::write(&fresh, held)?;
    fs::File::options().write(true).open(&fresh)?.sync_all()?;
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Cancelled.into());
    }
    paths::rename(&fresh, kept)?;
    Ok(())
}

/// `catalog` without the classes of the documents, which are not offered twice.
fn without(catalog: Catalog, ours: &[String]) -> Catalog {
    let held = |name: &str| ours.iter().any(|own| own == name);
    if !catalog.owners().iter().any(|owner| held(&owner.name)) {
        return catalog;
    }
    let owners = catalog.owners().iter();
    let owners = owners.filter(|owner| !held(&owner.name)).cloned().collect();
    let domains = catalog.domains().to_vec();
    match Catalog::new(catalog.engine(), owners, domains) {
        Some(left) => left,
        None => catalog,
    }
}

/// What was known of `project` the last time it was asked, when that was with this `engine` and
/// the extensions and manifests it has now. The classes named in `ours` are of its documents.
pub fn stored_classes(
    root: &Path,
    (project, ours): (&Path, &[String]),
    engine: Option<&Path>,
    cancel: &AtomicBool,
) -> Option<Catalog> {
    let held = text(&place(root, project)).ok()?;
    let inputs = extensions::gather(project, cancel, &[]).ok()?;
    let manifests = manifest::gather(project, cancel).ok()?;
    let engine = Engine::capture(engine, cancel).ok()?;
    let good_for = identity(&engine.text(), inputs.digest(), manifests.digest());
    let catalog = opened(&held, &good_for)?;
    Some(without(catalog, ours))
}

/// What was last read of the classes of `project`, found without starting the engine: the ones
/// kept for the extensions, manifests and native code it has now, whichever engine read them.
/// The classes named in `ours` are of its documents.
pub fn last_stored_classes(
    root: &Path,
    (project, ours): (&Path, &[String]),
    cancel: &AtomicBool,
) -> Option<Catalog> {
    let held = text(&place(root, project)).ok()?;
    let engine = held.lines().next()?.split(' ').nth(2)?;
    let inputs = extensions::gather(project, cancel, &[]).ok()?;
    let manifests = manifest::gather(project, cancel).ok()?;
    let good_for = identity(engine, inputs.digest(), manifests.digest());
    let catalog = opened(&held, &good_for)?;
    Some(without(catalog, ours))
}

/// The names of the manifests `held` was read with.
fn manifests_of(held: &str) -> impl Iterator<Item = &str> {
    let line = held.lines().nth(1).into_iter();
    let names = line.flat_map(|line| line.split('\t'));
    names.filter(|name| !name.is_empty())
}

/// The manifests of `project` as they are now, and what was kept of its classes if they were ever
/// read. A broken manifest is refused, and so is one that is gone since then.
fn admitted(
    root: &Path,
    project: &Path,
    cancel: &AtomicBool,
) -> Result<(Manifests, Option<String>), StoreError> {
    let manifests = manifest::gather(project, cancel)?;
    let held = match text(&place(root, project)) {
        Ok(held) => Some(held),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let there = manifests.names();
    let before = held.as_deref().into_iter().flat_map(manifests_of);
    let gone = before.into_iter().find(|name| !there.contains(name));
    if let Some(gone) = gone.map(str::to_owned) {
        let why = "a manifest was removed after the classes of the project were read; \
                   synchronise the catalogue to accept this: ";
        return Err(StoreError::Manifest([why, &gone].concat()));
    }
    Ok((manifests, held))
}

/// The classes `held` keeps when they were read with these extensions and native code, whatever
/// manifests they were read with: what a manifest says of them can be checked again.
fn kept_classes(held: &str, inputs: u64) -> Option<Catalog> {
    let (head, rest) = held.split_once('\n')?;
    let mut last = head.rsplitn(4, ' ');
    let (cores, _, read_with) = (last.next()?, last.next()?, last.next()?);
    let same = read_with == inputs.to_string() && cores == compiler::cores_digest().to_string();
    same.then_some(())?;
    let (_, body) = rest.split_once('\n')?;
    read(body).ok()
}

/// Refuse, without running anything of `project` nor the engine, what a build would refuse of its
/// manifests as far as the store at `root` tells: one that is broken or was removed, one that does
/// not work with the engine last read, and a class, member, signature or pin that the classes read
/// with these extensions do not have.
pub fn check_manifests(root: &Path, project: &Path, cancel: &AtomicBool) -> Result<(), StoreError> {
    let (manifests, held) = admitted(root, project, cancel)?;
    if manifests.names().is_empty() {
        return Ok(());
    }
    let kept = held.as_deref().and_then(|held| {
        let inputs = extensions::gather(project, cancel, &[]).ok()?;
        kept_classes(held, inputs.digest())
    });
    let newest = super::last_stored(root, cancel).map(|held| held.catalog);
    if let Some(known) = newest.as_ref().or(kept.as_ref()) {
        manifests.admit(known.engine())?;
    }
    if let Some(catalog) = kept {
        manifests.annotate(catalog)?;
    }
    Ok(())
}

/// The classes a build of `project` is held to, with its manifests checked against what the engine
/// reports now. What was kept serves only while the engine, the extensions and the manifests are
/// those it was read with; otherwise the engine is asked again, as by a sync, which loads the
/// extensions of the project. Nothing when the project has no manifest and was never read.
pub fn checked_classes(
    root: &Path,
    engine: Option<&Path>,
    (project, ours): (&Path, &[String]),
    cancel: &AtomicBool,
) -> Result<Option<Catalog>, StoreError> {
    let (manifests, held) = admitted(root, project, cancel)?;
    if held.is_none() && manifests.names().is_empty() {
        return Ok(None);
    }
    if let Some(catalog) = stored_classes(root, (project, ours), engine, cancel) {
        return Ok(Some(catalog));
    }
    let known = match stored(root, engine, cancel).filter(|held| held.current) {
        Some(held) => held.catalog,
        None => refresh(root, engine, cancel)?,
    };
    let found = refresh_classes(root, engine, (project, ours), &known, cancel)?;
    Ok(Some(found.catalog))
}

/// Every name of the engine, for the engine to tell apart what the project adds.
fn names(catalog: &Catalog) -> String {
    let mut out = String::new();
    for owner in catalog.owners() {
        out.push_str(&owner.name);
        out.push('\n');
    }
    for domain in catalog.domains() {
        out.push_str("enum::");
        out.push_str(&domain.name);
        out.push('\n');
    }
    out
}

/// Why what the engine said does not prove that it loaded the extensions made of `files`: that
/// it ended well and left an answer that reads is not proof.
fn unloaded(answer: &Answer, files: &[&str]) -> Option<String> {
    let lines = answer.stdout.lines().chain(answer.stderr.lines());
    let failed: Vec<&str> = lines
        .filter(|line| line.contains("ERROR"))
        .filter(|line| {
            let spelled = line.replace('\\', "/");
            spelled.contains("GDExtension") || files.iter().any(|file| spelled.contains(file))
        })
        .collect();
    if !failed.is_empty() {
        let said = failed.join("\n");
        return Some(["Godot did not load an extension:\n", last_words(&said)].concat());
    }
    let ended = answer.stdout.lines().any(|line| line.trim() == MARKER);
    (!ended).then(|| {
        [
            "Godot did not say that it read the classes: ",
            last_words(&answer.stderr),
        ]
        .concat()
    })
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
    // What the manifests alone tell is refused before any library is loaded.
    let manifests = manifest::gather(path, cancel)?;
    manifests.admit(known.engine())?;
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
    fs::write(&list, names(known))?;
    let spelled = |path: &Path| -> Result<String, StoreError> {
        let text = path.to_str().map(|text| text.replace('\\', "/"));
        text.ok_or(StoreError::Refused("a path the engine cannot be given"))
    };
    let (path_text, answer_text, list) = (spelled(&scratch)?, spelled(&answer)?, spelled(&list)?);
    let args = ["--path", &path_text, "--", "catalog", &answer_text, &list];
    let said = ask(&engine, dir, &args, cancel)?;
    if let Some(why) = unloaded(&said, &inputs.names()) {
        return Err(StoreError::Rejected(why));
    }
    if !answer.is_file() {
        return Err(StoreError::Rejected(last_words(&said.stderr).to_owned()));
    }
    let found = text(&answer)?;
    let found = json::parse(&found).ok_or(DAMAGED)?;
    let Found { catalog, broken } = project(&found, known).ok_or(DAMAGED)?;
    let catalog = manifests.annotate(catalog)?;
    // The answer is kept only for the extensions and manifests it was asked with.
    if extensions::gather(path, cancel, &[])?.digest() != inputs.digest()
        || manifest::gather(path, cancel)?.digest() != manifests.digest()
    {
        return Err(StoreError::Refused(
            "an extension of the project changed while it was being looked at",
        ));
    }
    let good_for = identity(&engine.text(), inputs.digest(), manifests.digest());
    let held = entry(&good_for, &manifests.names(), &catalog);
    if opened(&held, &good_for).as_ref() != Some(&catalog) {
        return Err(StoreError::Refused("a catalog does not read back"));
    }
    publish(dir, &place(root, path), &held, cancel)?;
    let catalog = without(catalog, ours);
    Ok(ProjectClasses { catalog, broken })
}
