//! What a request to open a project means. There is one resolution, it runs on
//! a worker, it only reads, and it answers with one decision for what it finds.

use super::templates::OUTPUTS;
use super::{Candidate, Request};
use crate::storage::manifest;
use crate::storage::{self, Disk, Loaded, StoreError, journal, resource_tools};
use crate::studio::build::project::{Folder, same_file};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
mod tests;

const SETTINGS: &str = "project.godot";

/// Where the records of interrupted work are kept, when there is a state folder.
#[derive(Clone, Debug, Default)]
pub struct Records {
    /// The journals of saves of several documents.
    pub journals: Option<PathBuf>,
    /// The state folder that holds the records of changes of project files.
    pub state: Option<PathBuf>,
}

/// Work that was cut and has to be recovered before anything is read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interrupted {
    /// Saves of several documents. Which files they hold is not known here, so
    /// any project may be affected.
    Saves,
    /// A change of the files of this project.
    Files,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Cause {
    /// It could not be reached or read, or what it holds is no document.
    File(StoreError),
    Manifest(manifest::Problem),
    /// A link, a junction or an entry of the wrong kind stands on the way.
    Redirected,
    Missing,
    /// The folder of the document is not part of the engine project.
    Excluded,
    /// The project has documents and its manifest names none.
    Undeclared,
    /// What a walk of the folder or the reader of the settings said.
    Told(String),
}

impl Cause {
    pub fn message(&self) -> String {
        match self {
            Self::File(error) => {
                let mut text = String::from(error.message());
                if let Some(told) = error.told() {
                    text.extend([" ", &told]);
                }
                text
            }
            Self::Manifest(problem) => String::from(problem.message()),
            Self::Redirected => String::from(
                "A link, junction or entry of the wrong kind stands where an ordinary file is expected.",
            ),
            Self::Missing => String::from("The file does not exist."),
            Self::Excluded => {
                String::from("The document is in a folder that is not part of the project.")
            }
            Self::Undeclared => String::from("The project file names no startup document."),
            Self::Told(text) => text.clone(),
        }
    }
}

/// What could not be taken, and why.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refusal {
    path: PathBuf,
    cause: Cause,
}

impl Refusal {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub const fn cause(&self) -> &Cause {
        &self.cause
    }
}

/// What a request comes to. It is shown or acted on, never kept. A request to
/// reopen only goes on by itself with [`Self::Open`] or [`Self::Bare`].
#[derive(Clone, Debug)]
pub enum Decision {
    /// A sound manifest, and the document it declares, read.
    Open(Candidate, Box<Loaded>),
    /// A manifest without a startup document in a project without documents.
    Bare(Candidate),
    /// The manifest is understood and its startup document is not one to open.
    Repair(Candidate, Refusal),
    /// More than one entry claims to be the manifest, or one that cannot be.
    Conflict(Vec<manifest::Candidate>),
    /// A manifest that cannot be taken, an unsafe path or a failed reading.
    Rejected(Refusal),
    /// A sound manifest without engine settings that can be read.
    Incomplete(Refusal),
    /// An engine project with documents and no manifest.
    Upgrade(Candidate),
    /// An engine project with neither: it is reviewed before it is adopted.
    Review(Candidate),
    /// Documents in a folder that is no project: each is opened on its own.
    Documents(Candidate),
    /// Only what a new project that was not finished leaves. It says nothing
    /// about who made it.
    Partial(Candidate),
    /// A folder with no project and no documents.
    NoProject(PathBuf),
    /// The file asked for is not the manifest of its folder. No other is taken.
    Locate(PathBuf),
    /// Recovery comes first, and only the user starts it.
    Recover {
        root: PathBuf,
        left: Interrupted,
    },
    Cancelled,
}

/// Why the declared document was not read.
enum Unopened {
    Repair(Refusal),
    Rejected(Refusal),
}

/// A decision that ends the resolution early.
type Stop = Box<Decision>;

/// Say what `request` comes to. Nothing is written and nothing is activated.
pub fn resolve(request: Request, records: &Records, cancel: &AtomicBool) -> Decision {
    match inspect(request, records, cancel) {
        Ok(decision) => decision,
        Err(stopped) => *stopped,
    }
}

fn going(cancel: &AtomicBool) -> Result<(), Stop> {
    if cancel.load(Ordering::Acquire) {
        return Err(Decision::Cancelled.into());
    }
    Ok(())
}

fn refusal(path: &Path, cause: Cause) -> Refusal {
    Refusal {
        path: path.to_path_buf(),
        cause,
    }
}

fn rejected(path: &Path, cause: Cause) -> Decision {
    Decision::Rejected(refusal(path, cause))
}

fn cause_of(error: StoreError) -> Cause {
    match error {
        StoreError::Moved => Cause::Redirected,
        error => Cause::File(error),
    }
}

/// The folder `dir` leads to.
fn real(dir: &Path) -> Result<PathBuf, StoreError> {
    let found = std::fs::canonicalize(dir).map_err(|error| storage::classify(&error))?;
    if found.is_dir() {
        Ok(found)
    } else {
        Err(StoreError::InvalidPath)
    }
}

/// Whether something is there. Only "not found" counts as absent.
fn present(path: &Path) -> Result<bool, StoreError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(storage::classify(&error)),
    }
}

fn root_of(request: &Request) -> Result<PathBuf, Stop> {
    let found = match request {
        Request::OpenManifest { path, .. } => {
            let locate = || Decision::Locate(path.clone());
            let parent = path.parent().ok_or_else(locate)?;
            real(parent).map_err(|error| match error {
                StoreError::NotFound => locate(),
                error => rejected(parent, Cause::File(error)),
            })
        }
        Request::OpenFolder(dir) | Request::ImportFolder(dir) | Request::Reopen(dir) => {
            real(dir).map_err(|error| rejected(dir, Cause::File(error)))
        }
    };
    Ok(found?)
}

/// Stop at interrupted work. A record that cannot be looked for is not "none".
fn recovered(root: &Path, records: &Records) -> Result<(), Stop> {
    let stop = |left| Decision::Recover {
        root: root.to_path_buf(),
        left,
    };
    if let Some(journals) = &records.journals
        && journal::pending(journals).map_err(|error| rejected(journals, Cause::File(error)))?
    {
        return Err(stop(Interrupted::Saves).into());
    }
    if let Some(state) = &records.state
        && resource_tools::recorded(state, root)
            .map_err(|error| rejected(state, Cause::File(error)))?
    {
        return Err(stop(Interrupted::Files).into());
    }
    Ok(())
}

/// Whether the folder has engine settings; an error when they cannot be read.
fn settings(root: &Path) -> Result<bool, Refusal> {
    let named = root.join(SETTINGS);
    let refused = |cause| refusal(&named, cause);
    let path =
        manifest::contained(root, Path::new(SETTINGS)).map_err(|error| refused(cause_of(error)))?;
    if !present(&path).map_err(|error| refused(Cause::File(error)))? {
        return Ok(false);
    }
    // Reading them is what says they are sound; the actions are not wanted.
    builder::actions(root).map_err(|error| refused(Cause::Told(error.to_string())))?;
    Ok(true)
}

/// Every document of the folder. A walk that fails says nothing about them.
fn walk(folder: &Folder, cancel: &AtomicBool) -> Result<Vec<PathBuf>, Stop> {
    going(cancel)?;
    match folder.files(cancel) {
        Ok(documents) => Ok(documents),
        Err(why) => {
            // A walk that was told to stop is not a folder that cannot be read.
            going(cancel)?;
            Err(rejected(folder.path(), Cause::Told(why)).into())
        }
    }
}

/// Read the document the manifest declares, without looking for any other.
fn declared(folder: &Folder, entry: &Path) -> Result<Loaded, Unopened> {
    let named = folder.path().join(entry);
    let unsafe_to = |error| Unopened::Rejected(refusal(&named, cause_of(error)));
    let path = manifest::contained(folder.path(), entry).map_err(unsafe_to)?;
    let repair = |cause| Unopened::Repair(refusal(&path, cause));
    if !present(&path).map_err(unsafe_to)? {
        return Err(repair(Cause::Missing));
    }
    if !folder.admits(&path) {
        return Err(repair(Cause::Excluded));
    }
    storage::load(&Disk, &path).map_err(|error| match error {
        StoreError::NotFound => repair(Cause::Missing),
        StoreError::Format(_) | StoreError::NotText | StoreError::TooLarge => {
            repair(Cause::File(error))
        }
        // It may well be there and be sound: trying again is what helps.
        error => unsafe_to(error),
    })
}

fn inspect(request: Request, records: &Records, cancel: &AtomicBool) -> Result<Decision, Stop> {
    going(cancel)?;
    let root = root_of(&request)?;
    recovered(&root, records)?;
    going(cancel)?;
    let claimed =
        manifest::candidates(&root).map_err(|error| rejected(&root, Cause::File(error)))?;
    if claimed.len() > 1 || claimed.iter().any(|held| held.irregular().is_some()) {
        return Ok(Decision::Conflict(claimed));
    }
    let file = claimed.first().map(manifest::Candidate::path);
    if let Request::OpenManifest { path, .. } = &request {
        let asked = path.file_name().map(|name| root.join(name));
        if !file
            .zip(asked)
            .is_some_and(|(held, asked)| same_file(held, &asked))
        {
            return Ok(Decision::Locate(path.clone()));
        }
    }
    let folder =
        Folder::of(&root).ok_or_else(|| rejected(&root, Cause::File(StoreError::Moved)))?;
    let candidate = Candidate {
        root,
        request,
        manifest: None,
        documents: Vec::new(),
        granted: false,
    };
    match file {
        Some(file) => {
            let decision = native(&folder, candidate, file, cancel)?;
            // What was clean before the reading may not be so by now.
            if matches!(decision, Decision::Open(..) | Decision::Bare(_)) {
                recovered(folder.path(), records)?;
            }
            Ok(decision)
        }
        None => foreign(&folder, candidate, cancel),
    }
}

/// A folder with its one manifest.
fn native(
    folder: &Folder,
    mut candidate: Candidate,
    file: &Path,
    cancel: &AtomicBool,
) -> Result<Decision, Stop> {
    let held = manifest::read(file).map_err(|failure| {
        let cause = match failure.cause() {
            manifest::Cause::File(error) => cause_of(error),
            manifest::Cause::Content(problem) => Cause::Manifest(problem),
        };
        rejected(failure.path(), cause)
    })?;
    match settings(folder.path()) {
        Ok(true) => {}
        Ok(false) => {
            let named = folder.path().join(SETTINGS);
            return Ok(Decision::Incomplete(refusal(&named, Cause::Missing)));
        }
        Err(refused) => return Ok(Decision::Incomplete(refused)),
    }
    let entry = held.entry().map(Path::to_path_buf);
    let undeclared = refusal(held.path(), Cause::Undeclared);
    candidate.manifest = Some(held);
    going(cancel)?;
    let unfit = match entry.map(|entry| declared(folder, &entry)) {
        Some(Ok(loaded)) => {
            going(cancel)?;
            return Ok(Decision::Open(candidate, Box::new(loaded)));
        }
        Some(Err(Unopened::Rejected(refused))) => return Ok(Decision::Rejected(refused)),
        Some(Err(Unopened::Repair(refused))) => Some(refused),
        None => None,
    };
    candidate.documents = walk(folder, cancel)?;
    Ok(match unfit {
        Some(refused) => Decision::Repair(candidate, refused),
        None if candidate.documents.is_empty() => Decision::Bare(candidate),
        None => Decision::Repair(candidate, undeclared),
    })
}

/// Whether the folder holds nothing but what a new project leaves before its
/// engine settings: its folders, then its files in the order they are written.
fn unfinished(root: &Path) -> std::io::Result<bool> {
    // What a publication that was cut may leave behind.
    let staged = |name: &str| name.starts_with('.') && name.ends_with(".tmp");
    let written = || OUTPUTS.iter().copied().filter(|output| *output != SETTINGS);
    let mut folders = Vec::new();
    let mut files = Vec::new();
    let mut open = Vec::from([(root.to_path_buf(), String::new())]);
    while let Some((folder, prefix)) = open.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = [&prefix, &*entry.file_name().to_string_lossy()].concat();
            let leads = [&name, "/"].concat();
            if kind.is_dir() && written().any(|output| output.starts_with(&leads)) {
                open.push((entry.path(), leads));
                folders.push(name);
            } else if kind.is_file() && written().any(|output| output == name) {
                files.push(name);
            } else if !staged(entry.file_name().to_string_lossy().as_ref()) {
                return Ok(false);
            }
        }
    }
    // Both folders are made before the first file, and `graphs` first.
    let made = |wanted: &str| folders.iter().any(|held| held == wanted);
    let in_order = written()
        .skip_while(|output| files.iter().any(|held| held == output))
        .all(|output| files.iter().all(|held| held != output));
    Ok(made("graphs") && in_order && (files.is_empty() || made("scenes")))
}

/// A folder without a manifest.
fn foreign(
    folder: &Folder,
    mut candidate: Candidate,
    cancel: &AtomicBool,
) -> Result<Decision, Stop> {
    let engine = settings(folder.path()).map_err(Decision::Rejected)?;
    candidate.documents = walk(folder, cancel)?;
    let unreadable = |error| rejected(folder.path(), Cause::File(storage::classify(&error)));
    if !engine && unfinished(folder.path()).map_err(unreadable)? {
        return Ok(Decision::Partial(candidate));
    }
    Ok(match (engine, candidate.documents.is_empty()) {
        (true, false) => Decision::Upgrade(candidate),
        (true, true) => Decision::Review(candidate),
        (false, false) => Decision::Documents(candidate),
        (false, true) => Decision::NoProject(candidate.root),
    })
}
