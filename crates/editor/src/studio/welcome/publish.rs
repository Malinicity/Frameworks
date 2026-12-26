//! The one writer of the files of a new or adopted project. Folders and files
//! are created exclusively, each under the real root and read back, and the
//! project file comes last. Nothing is ever replaced or deleted: what stops it
//! is reported, and a retry goes on only over what is recognized.

use super::open::Records;
use crate::storage::{
    self, Base, Expect, Fs, StoreError, Warning, classify, journal, manifest, resource_tools,
};
use crate::studio::build::project::same_file;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// What has to be at the root before the first write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Expected {
    /// Nothing: the folder is created.
    Absent,
    /// A folder with nothing in it.
    Empty,
    /// A project that already has content, for adoption.
    Present,
}

/// One file to create, by its path relative to the root, written with `/`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Output {
    pub path: String,
    pub bytes: Vec<u8>,
}

impl Output {
    pub fn new(path: &str, bytes: Vec<u8>) -> Self {
        Self {
            path: String::from(path),
            bytes,
        }
    }
}

/// Everything a publication writes, frozen before the first write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    /// The root, under its real parent.
    pub root: PathBuf,
    pub expected: Expected,
    /// Folders under the root, each after the one that holds it. An existing one
    /// is taken only for a [`Expected::Present`] root.
    pub folders: Vec<String>,
    pub outputs: Vec<Output>,
    /// The project file, published after every other output.
    pub manifest: Output,
}

impl Plan {
    /// Every output in the order of publication.
    pub fn all(&self) -> impl Iterator<Item = &Output> {
        self.outputs.iter().chain([&self.manifest])
    }
}

/// What this session created, which is what a retry recognizes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Made {
    root: bool,
    folders: Vec<String>,
    files: Vec<String>,
}

/// Where a publication stopped and why.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stop {
    pub path: PathBuf,
    pub why: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    pub made: Made,
    /// The outputs that were created, and the ones that were not.
    pub published: Vec<String>,
    pub missing: Vec<String>,
    /// Nothing when every output is in place and read back.
    pub stopped: Option<Stop>,
    /// A temporary file of this publication could not be removed.
    pub staging_left: bool,
    /// The root holds these outputs and nothing else.
    pub alone: bool,
}

fn stop(path: &Path, why: &str) -> Stop {
    Stop {
        path: path.to_path_buf(),
        why: String::from(why),
    }
}

fn failed(path: &Path, error: StoreError) -> Stop {
    stop(path, error.message())
}

fn refused(path: &Path, error: &std::io::Error) -> Stop {
    failed(path, classify(error))
}

fn under(root: &Path, relative: &str) -> PathBuf {
    let parts = relative.split('/');
    parts.fold(root.to_path_buf(), |path, part| path.join(part))
}

fn holds(files: &impl Fs, path: &Path, bytes: &[u8]) -> bool {
    files
        .read(path, bytes.len())
        .is_ok_and(|held| held == bytes)
}

/// The first entry under `root` that is neither one of `folders` nor a file of
/// `outputs` that holds its bytes. Hidden entries count.
fn stranger(
    files: &impl Fs,
    root: &Path,
    folders: &[String],
    outputs: &[&Output],
) -> Result<Option<PathBuf>, Stop> {
    let mut open = Vec::from([(root.to_path_buf(), String::new())]);
    while let Some((folder, prefix)) = open.pop() {
        let listing = fs::read_dir(&folder).map_err(|error| refused(&folder, &error))?;
        for entry in listing {
            let entry = entry.map_err(|error| refused(&folder, &error))?;
            let path = entry.path();
            // The entry itself: a link is followed by neither question.
            let found = entry.metadata().map_err(|error| refused(&path, &error))?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                return Ok(Some(path));
            };
            let relative = [prefix.as_str(), &name].concat();
            if found.is_dir() && folders.contains(&relative) {
                open.push((path, [relative.as_str(), "/"].concat()));
                continue;
            }
            let ours = found.is_file()
                && outputs
                    .iter()
                    .any(|held| held.path == relative && holds(files, &path, &held.bytes));
            if !ours {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

struct Writer<'a, F> {
    files: &'a F,
    plan: &'a Plan,
    records: &'a Records,
    made: Made,
    retry: bool,
    staging_left: bool,
}

impl<F: Fs> Writer<'_, F> {
    /// A link, a junction or a moved parent would redirect what comes next.
    fn same_root(&self) -> Result<(), Stop> {
        let root = &self.plan.root;
        let found = self
            .files
            .resolve(root)
            .map_err(|error| failed(root, error))?;
        if same_file(&found, root) {
            Ok(())
        } else {
            Err(failed(root, StoreError::Moved))
        }
    }

    fn no_interrupted_saves(&self) -> Result<(), Stop> {
        let Some(journals) = &self.records.journals else {
            return Ok(());
        };
        if journal::pending(journals).map_err(|error| failed(journals, error))? {
            return Err(stop(journals, "Interrupted saves wait for recovery."));
        }
        Ok(())
    }

    fn root(&mut self) -> Result<(), Stop> {
        let root = &self.plan.root;
        let absent = self.plan.expected == Expected::Absent && !self.made.root;
        match fs::symlink_metadata(root) {
            Err(error) if absent && error.kind() == ErrorKind::NotFound => {
                fs::create_dir(root).map_err(|error| refused(root, &error))?;
                self.made.root = true;
            }
            Err(error) => return Err(refused(root, &error)),
            Ok(_) if absent => {
                return Err(stop(
                    root,
                    "The folder appeared after the form was checked.",
                ));
            }
            Ok(found) if !found.is_dir() => return Err(failed(root, StoreError::Moved)),
            Ok(_) => {}
        }
        self.same_root()?;
        if let Some(state) = &self.records.state
            && resource_tools::recorded(state, root).map_err(|error| failed(state, error))?
        {
            return Err(stop(
                root,
                "An interrupted change of files waits for recovery.",
            ));
        }
        Ok(())
    }

    /// The exhaustive check of a new project's folder: empty at first, and on a
    /// retry only what was made here and files equal to the plan's.
    fn recognized(&self) -> Result<(), Stop> {
        if self.plan.expected == Expected::Present {
            return Ok(());
        }
        let outputs: Vec<&Output> = self.plan.all().filter(|_| self.retry).collect();
        match stranger(self.files, &self.plan.root, &self.made.folders, &outputs)? {
            Some(found) => Err(stop(&found, "The folder holds something that is not ours.")),
            None => Ok(()),
        }
    }

    fn folders(&mut self) -> Result<(), Stop> {
        for name in &self.plan.folders {
            self.same_root()?;
            let path = under(&self.plan.root, name);
            let real = || fs::symlink_metadata(&path).is_ok_and(|found| found.is_dir());
            if self.made.folders.contains(name) {
                if !real() {
                    return Err(failed(&path, StoreError::Moved));
                }
                continue;
            }
            match fs::create_dir(&path) {
                Ok(()) => self.made.folders.push(name.clone()),
                Err(error)
                    if error.kind() == ErrorKind::AlreadyExists
                        && self.plan.expected == Expected::Present
                        && real() => {}
                Err(error) => return Err(refused(&path, &error)),
            }
        }
        Ok(())
    }

    /// Where `output` goes, under the root as it still is.
    fn place(&self, output: &Output) -> Result<PathBuf, Stop> {
        self.same_root()?;
        manifest::contained(&self.plan.root, Path::new(&output.path))
            .map_err(|error| failed(&under(&self.plan.root, &output.path), error))
    }

    fn publish(&mut self, output: &Output) -> Result<(), Stop> {
        let path = self.place(output)?;
        match fs::symlink_metadata(&path) {
            Ok(_) if self.retry && holds(self.files, &path, &output.bytes) => {
                self.created(output);
                return Ok(());
            }
            Ok(_) => return Err(failed(&path, StoreError::Exists)),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(refused(&path, &error)),
        }
        self.name(output, &path, Expect::Absent)
    }

    fn name(&mut self, output: &Output, path: &Path, expect: Expect) -> Result<(), Stop> {
        let published = storage::publish(self.files, path, &output.bytes, expect);
        let published = published.map_err(|held| {
            self.staging_left |= held.staging_left;
            failed(path, held.error)
        })?;
        self.created(output);
        self.staging_left |= published.warning == Some(Warning::StagingLeft);
        // Nothing is chained to a file that was not read back, warned or not.
        if holds(self.files, path, &output.bytes) {
            Ok(())
        } else {
            Err(stop(path, Warning::Unconfirmed.message()))
        }
    }

    /// The one project file of the plan takes the place of what `base` was read
    /// from, and of nothing else.
    fn replaced(&mut self, base: Base) -> Result<(), Stop> {
        self.no_interrupted_saves()?;
        self.root()?;
        self.sole_manifest()?;
        let manifest = &self.plan.manifest;
        let path = self.place(manifest)?;
        self.name(manifest, &path, Expect::Matches(base))?;
        self.sole_manifest()
    }

    fn created(&mut self, output: &Output) {
        if !self.made.files.contains(&output.path) {
            self.made.files.push(output.path.clone());
        }
    }

    /// The project files that stand at the root.
    fn claimed(&self) -> Result<Vec<manifest::Candidate>, Stop> {
        let root = &self.plan.root;
        manifest::candidates(root).map_err(|error| failed(root, error))
    }

    /// Exactly the one project file of the plan.
    fn sole_manifest(&self) -> Result<(), Stop> {
        let path = under(&self.plan.root, &self.plan.manifest.path);
        let claimed = self.claimed()?;
        if let [held] = claimed.as_slice()
            && held.irregular().is_none()
            && same_file(held.path(), &path)
        {
            return Ok(());
        }
        let mut why = String::from("Expected one project file and found:");
        for held in &claimed {
            why.push(' ');
            why.push_str(&storage::display(held.path()));
        }
        why.push_str(". All are kept.");
        Err(stop(&path, &why))
    }

    fn manifest(&mut self) -> Result<(), Stop> {
        let manifest = &self.plan.manifest;
        let path = under(&self.plan.root, &manifest.path);
        // A folder cannot be locked: the name is looked for right before.
        let claimed = self.claimed()?;
        let written = self.retry && holds(self.files, &path, &manifest.bytes);
        if !claimed.is_empty() && !written {
            self.sole_manifest()?;
            return Err(failed(&path, StoreError::Exists));
        }
        if !written {
            self.publish(manifest)?;
        } else {
            self.created(manifest);
        }
        self.sole_manifest()
    }

    fn all(&mut self) -> Result<(), Stop> {
        self.no_interrupted_saves()?;
        self.root()?;
        self.recognized()?;
        self.folders()?;
        for output in &self.plan.outputs {
            self.publish(output)?;
        }
        self.manifest()?;
        // Every output once more, now that all are there.
        self.same_root()?;
        for output in self.plan.all() {
            let path = under(&self.plan.root, &output.path);
            if !holds(self.files, &path, &output.bytes) {
                return Err(failed(&path, StoreError::Changed));
            }
        }
        self.sole_manifest()
    }
}

/// Publish `plan`. `before` is what an earlier attempt of this session made of
/// the same plan, when this is its retry.
pub fn write(files: &impl Fs, plan: &Plan, records: &Records, before: Option<&Made>) -> Report {
    let mut writer = Writer {
        files,
        plan,
        records,
        made: before.map_or_else(Made::default, Clone::clone),
        retry: before.is_some(),
        staging_left: false,
    };
    let stopped = writer.all().err();
    writer.report(stopped)
}

/// Replace the project file at the root of `plan`, which has no other output,
/// while it still holds what `base` was read from.
pub fn replace(files: &impl Fs, plan: &Plan, records: &Records, base: Base) -> Report {
    let mut writer = Writer {
        files,
        plan,
        records,
        made: Made::default(),
        retry: false,
        staging_left: false,
    };
    let stopped = writer.replaced(base).err();
    writer.report(stopped)
}

impl<F: Fs> Writer<'_, F> {
    fn report(self, stopped: Option<Stop>) -> Report {
        let plan = self.plan;
        let outputs: Vec<&Output> = plan.all().collect();
        let alone = stopped.is_none()
            && plan.expected != Expected::Present
            && stranger(self.files, &plan.root, &plan.folders, &outputs)
                .is_ok_and(|found| found.is_none());
        let (published, missing) = plan
            .all()
            .map(|output| output.path.clone())
            .partition(|path| self.made.files.contains(path));
        Report {
            made: self.made,
            published,
            missing,
            stopped,
            staging_left: self.staging_left,
            alone,
        }
    }
}

#[cfg(test)]
mod tests;
