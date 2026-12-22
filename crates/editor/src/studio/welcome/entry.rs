//! The one change of which document a project opens. Upgrade creates its first
//! project file; Repair and Set as Startup Document replace the one that was
//! read. The document is verified in memory and only the project file is
//! written.

use super::open::{Cause, Records};
use super::publish::{self, Expected, Output, Plan};
use crate::storage::manifest::{self, Manifest};
use crate::storage::{self, Base, Disk};
use crate::studio::build::project::{Folder, same_file};
use std::path::{Path, PathBuf};
use visual::authoring::Authoring;

const GONE: &str = "The folder of the project is not where it was.";
const CHANGED: &str = "The document changed on disk after it was verified.";
const UNSAVED: &str = "The file changed on disk since the document was saved.";
const UNNAMED: &str = "The name of the project file cannot be written again.";

#[derive(Clone, Debug, Eq, PartialEq)]
enum Against {
    /// No project file: one is created and nothing is replaced.
    Absent,
    /// The one that was read: only it is replaced, while it holds the same.
    Held(Manifest),
}

/// One change as it is put to the user, against what was read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Order {
    /// The real folder of the project.
    root: PathBuf,
    against: Against,
    /// The new startup document, relative to the root.
    entry: PathBuf,
    /// What that document held when it was verified.
    document: Base,
}

impl Order {
    /// The first project file of `root`.
    pub fn create(root: &Path, entry: &Path, document: Base) -> Self {
        Self {
            root: root.to_path_buf(),
            against: Against::Absent,
            entry: entry.to_path_buf(),
            document,
        }
    }

    /// The project file that was read as `held`, with another document.
    pub(in crate::studio) fn replace(
        root: &Path,
        held: Manifest,
        entry: &Path,
        document: Base,
    ) -> Self {
        Self {
            against: Against::Held(held),
            ..Self::create(root, entry, document)
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn entry(&self) -> &Path {
        &self.entry
    }

    /// The startup document as the project file names it now.
    pub fn previous(&self) -> Option<&Path> {
        match &self.against {
            Against::Absent => None,
            Against::Held(held) => held.entry(),
        }
    }

    pub fn document_path(&self) -> PathBuf {
        self.root.join(&self.entry)
    }

    pub fn manifest_path(&self) -> PathBuf {
        match &self.against {
            Against::Absent => self.root.join(manifest::folder_name(&self.root)),
            Against::Held(held) => held.path().to_path_buf(),
        }
    }
}

/// Read the document at `relative` of the project at `root` and restore it in
/// memory. Nothing of the Workspace changes.
pub fn verify(root: &Path, relative: &Path) -> Result<Base, String> {
    let folder = Folder::of(root).ok_or_else(|| String::from(GONE))?;
    let path = manifest::contained(folder.path(), relative)
        .map_err(|error| Cause::File(error).message())?;
    if !folder.admits(&path) {
        return Err(Cause::Excluded.message());
    }
    let loaded = storage::load(&Disk, &path).map_err(|error| Cause::File(error).message())?;
    Authoring::restore(&loaded.document).map_err(|error| String::from(error.message()))?;
    Ok(loaded.base)
}

/// Verify the document once more and write the project file. An error means the
/// change is not in place; the answer says whether a temporary file was left.
pub(in crate::studio) fn commit(order: &Order, records: &Records) -> Result<bool, String> {
    if verify(&order.root, &order.entry)? != order.document {
        return Err(String::from(CHANGED));
    }
    let bytes = manifest::encode(Some(&order.entry)).map_err(manifest::Problem::message)?;
    let path = order.manifest_path();
    let name = path.file_name().and_then(|name| name.to_str());
    let plan = Plan {
        root: order.root.clone(),
        expected: Expected::Present,
        folders: Vec::new(),
        outputs: Vec::new(),
        manifest: Output::new(name.ok_or_else(|| String::from(UNNAMED))?, bytes),
    };
    let report = match &order.against {
        Against::Absent => publish::write(&Disk, &plan, records, None),
        Against::Held(held) => publish::replace(&Disk, &plan, records, held.base()),
    };
    match report.stopped {
        Some(stop) => Err([&storage::display(&stop.path), ": ", &stop.why].concat()),
        None => Ok(report.staging_left),
    }
}

/// The one project file of `root`, read.
pub(in crate::studio) fn sole(root: &Path) -> Result<Manifest, String> {
    let claimed = manifest::candidates(root).map_err(|error| String::from(error.message()))?;
    match claimed.as_slice() {
        [one] if one.irregular().is_none() => {
            manifest::read(one.path()).map_err(|failure| String::from(failure.message()))
        }
        _ => Err(String::from(
            "The folder does not hold exactly one ordinary project file.",
        )),
    }
}

/// What making the saved document at `path`, which held `saved`, the startup
/// document of `root` would change: nothing when it already is.
pub(in crate::studio) fn propose(
    root: &Path,
    path: &Path,
    saved: Base,
) -> Result<Option<Order>, String> {
    let held = sole(root)?;
    let depth = root.components().count();
    let relative: PathBuf = path.components().skip(depth).collect();
    if held
        .entry()
        .is_some_and(|entry| same_file(entry, &relative))
    {
        return Ok(None);
    }
    if verify(root, &relative)? != saved {
        return Err(String::from(UNSAVED));
    }
    Ok(Some(Order::replace(root, held, &relative, saved)))
}

/// What the project file of `root` says now, for a change that was refused.
pub(in crate::studio) fn standing(root: &Path) -> String {
    match sole(root) {
        Ok(held) => match held.entry() {
            Some(entry) => [
                "The project file on disk names ",
                &storage::display(entry),
                ".",
            ]
            .concat(),
            None => String::from("The project file on disk names no startup document."),
        },
        Err(why) => why,
    }
}
