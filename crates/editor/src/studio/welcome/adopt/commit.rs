//! The confirmed adoption, on a worker: the folder is read again and compared
//! with what was shown, then the document, the project file and the report are
//! created in that order, and the project is resolved like any other.

use super::plan::{DOCUMENT, FOLDER, Options, Plan, REPORT};
use super::report;
use crate::storage::{self, Expect, Fs, Warning, manifest};
use crate::studio::build::project::same_file;
use crate::studio::welcome::Request;
use crate::studio::welcome::document::{self, Class};
use crate::studio::welcome::flow::read_grant;
use crate::studio::welcome::open::{Decision, Records, resolve};
use crate::studio::welcome::publish::{self, Expected, Output};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::catalog::Catalog;

const UNLIKE: &str = "The project file changed since the adoption, so the report is not written";

/// The catalog kept from before. No engine is started and no project is asked.
pub(super) fn catalog(store: Option<&Path>, cancel: &AtomicBool) -> Option<Catalog> {
    let held = builder::last_stored(store?, cancel)?;
    Some(held.catalog)
}

/// One confirmation: what was shown and what was chosen.
pub(super) struct Order {
    pub seen: Arc<Plan>,
    pub options: Options,
    pub records: Records,
    pub store: Option<PathBuf>,
    pub preferences: Option<PathBuf>,
}

impl Order {
    /// What `request` comes to, with whether its root is allowed to run.
    fn look(&self, request: Request) -> Decision {
        let mut decision = resolve(request, &self.records, &AtomicBool::new(false));
        read_grant(&mut decision, self.preferences.as_deref());
        decision
    }
}

#[derive(Clone, Debug)]
pub enum Outcome {
    /// The folder is no longer one to adopt: what it is now.
    Left(Box<Decision>),
    /// It changed, and the new plan needs its own confirmation.
    Replanned(Arc<Plan>, Vec<&'static str>),
    /// Nothing was written.
    Refused(String),
    Stopped(Box<Stopped>),
    Adopted(Box<Adopted>),
}

/// A publication that did not come to an opened project.
#[derive(Clone, Debug)]
pub struct Stopped {
    pub title: &'static str,
    pub path: PathBuf,
    pub why: String,
    pub published: Vec<String>,
    pub missing: Vec<String>,
    pub staging_left: bool,
    /// The document stands without a project file: an Upgrade registers it.
    pub upgrade: bool,
}

#[derive(Clone, Debug)]
pub struct Adopted {
    pub decision: Decision,
    /// The report that was asked for and not written.
    pub pending: Option<Pending>,
    pub staging_left: bool,
}

/// The bytes of a report that waits to be written, and the project file they
/// were made for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pending {
    root: PathBuf,
    manifest: String,
    held: Vec<u8>,
    report: Vec<u8>,
    why: String,
}

impl Pending {
    /// The project the report is of.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn why(&self) -> &str {
        &self.why
    }

    pub(super) fn failed(&mut self, why: String) {
        self.why = why;
    }

    /// A report of `root` that waits, for the decisions about it.
    #[cfg(test)]
    pub(in crate::studio) fn waiting(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            manifest: String::new(),
            held: Vec::new(),
            report: Vec::new(),
            why: String::new(),
        }
    }
}

/// Write the report while the project is as it was adopted. Another report is
/// never touched; the answer says whether a temporary file was left.
pub(super) fn write_report(files: &impl Fs, pending: &Pending) -> Result<bool, String> {
    let root = &pending.root;
    let told = |error: storage::StoreError| String::from(error.message());
    if !same_file(&files.resolve(root).map_err(told)?, root) {
        return Err(String::from(UNLIKE));
    }
    let claimed = manifest::candidates(root).map_err(told)?;
    let named = root.join(&pending.manifest);
    let unchanged = matches!(
        claimed.as_slice(),
        [one] if one.irregular().is_none()
            && same_file(one.path(), &named)
            && files.read(one.path(), pending.held.len()).is_ok_and(|held| held == pending.held)
    );
    if !unchanged {
        return Err(String::from(UNLIKE));
    }
    let path = manifest::contained(root, Path::new(REPORT)).map_err(told)?;
    let there = || {
        let held = files.read(&path, pending.report.len());
        held.is_ok_and(|held| held == pending.report)
    };
    // A write that could not be read back left these bytes: nothing is owed.
    if there() {
        return Ok(false);
    }
    let published = storage::publish(files, &path, &pending.report, Expect::Absent);
    let published = published.map_err(|failed| told(failed.error))?;
    if there() {
        Ok(published.warning == Some(Warning::StagingLeft))
    } else {
        Err(String::from(Warning::Unconfirmed.message()))
    }
}

fn stopped(order: &Order, made: publish::Report, stop: publish::Stop) -> Stopped {
    let has = |name: &str| made.published.iter().any(|held| held == name);
    let root = order.seen.root();
    let taken = || std::fs::symlink_metadata(root.join(DOCUMENT)).is_ok();
    let (title, upgrade) = if has(order.seen.manifest()) {
        ("The project file was written and not confirmed", false)
    } else if has(DOCUMENT) {
        ("Document created. Project registration incomplete.", true)
    } else if order.options.workspace && taken() {
        ("Another document is there. Nothing was registered.", false)
    } else {
        ("Project registration incomplete.", false)
    };
    Stopped {
        title,
        path: stop.path,
        why: stop.why,
        published: made.published,
        missing: made.missing,
        staging_left: made.staging_left,
        upgrade,
    }
}

/// The bytes of the first document, with the classes of the plan when asked.
fn first_document(
    plan: &Plan,
    options: Options,
    catalog: Option<&Catalog>,
) -> Result<Vec<u8>, &'static str> {
    let classes: Vec<Class<'_>> = plan.classes().iter().map(|made| made.class()).collect();
    let built = match catalog.filter(|_| options.skeletons && !classes.is_empty()) {
        Some(catalog) => document::build(catalog, &classes),
        None => document::empty(),
    };
    Ok(built?.bytes)
}

/// Adopt what was confirmed, if it is still what is there.
pub(super) fn adopt(files: &impl Fs, order: &Order) -> Outcome {
    let (root, options) = (order.seen.root(), order.options);
    let folder = order.look(Request::OpenFolder(root.to_path_buf()));
    if !matches!(&folder, Decision::Review(found) if same_file(found.root(), root)) {
        return Outcome::Left(Box::new(folder));
    }
    let cancel = AtomicBool::new(false);
    let catalog = catalog(order.store.as_deref(), &cancel);
    let again = match Plan::inspect(root, catalog.as_ref(), &cancel) {
        Ok(again) => again,
        Err(why) => return Outcome::Refused(why),
    };
    let differing = again.differences(&order.seen, options);
    if !differing.is_empty() {
        return Outcome::Replanned(Arc::new(again), differing);
    }
    if let Some(why) = again.unfit(options) {
        return Outcome::Refused(String::from(why));
    }

    let mut folders = Vec::new();
    let mut outputs = Vec::new();
    let mut entry = None;
    if options.workspace {
        match first_document(&again, options, catalog.as_ref()) {
            Ok(bytes) => outputs.push(Output::new(DOCUMENT, bytes)),
            Err(why) => return Outcome::Refused(String::from(why)),
        }
        folders.push(String::from(FOLDER));
        entry = Some(Path::new(DOCUMENT));
    }
    let held = match manifest::encode(entry) {
        Ok(held) => held,
        Err(problem) => return Outcome::Refused(String::from(problem.message())),
    };
    // Made before the first write, from the plan that was confirmed.
    let report = options.report.then(|| report::markdown(&again, options));
    let plan = publish::Plan {
        root: root.to_path_buf(),
        expected: Expected::Present,
        folders,
        outputs,
        manifest: Output::new(again.manifest(), held.clone()),
    };
    let mut made = publish::write(files, &plan, &order.records, None);
    if let Some(stop) = made.stopped.take() {
        return Outcome::Stopped(Box::new(stopped(order, made, stop)));
    }

    let mut staging_left = made.staging_left;
    let pending = report.and_then(|report| {
        let mut pending = Pending {
            root: root.to_path_buf(),
            manifest: again.manifest().to_owned(),
            held,
            report,
            why: String::new(),
        };
        match write_report(files, &pending) {
            Ok(left) => {
                staging_left |= left;
                None
            }
            Err(why) => {
                pending.failed(why);
                Some(pending)
            }
        }
    });
    let decision = order.look(Request::OpenManifest {
        path: root.join(again.manifest()),
        replacing: None,
    });
    Outcome::Adopted(Box::new(Adopted {
        decision,
        pending,
        staging_left,
    }))
}

#[cfg(test)]
mod tests;
