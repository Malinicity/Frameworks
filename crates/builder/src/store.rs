//! Generations of built libraries on disk.
//!
//! A generation is complete or it does not exist: its files are written under a
//! temporary name and the directory is renamed only when the last file is in
//! place. Which generation is active is said by receipts that only an admitted
//! activation writes, so a crash leaves the previous one or the new one, and a
//! failed or abandoned build never touches either.

mod activation;
mod build;
mod built;
mod laid;
mod layout;
mod prune;
mod test_run;

pub(crate) use layout::named;
pub(crate) use prune::KEPT;

use crate::environment::{Finding, Refusal};
use crate::manifest::{self, Manifest};
use crate::paths;
use crate::report::Report;
use crate::run::Failure;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use activation::{CommitGate, Recovery};
#[cfg(test)]
pub(crate) use build::identity;
pub(crate) use built::BUILDS;

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Cargo(Failure),
    /// Something the store will not do, or will not trust.
    Refused(&'static str),
    /// The engine did not load the library with the surface it promises; the
    /// text is the end of what the engine said.
    Rejected(String),
    /// A manifest of an extension does not hold; the text names it and why.
    Manifest(String),
    /// A handwritten module that cannot be taken; the text names the file and
    /// why.
    Modules(String),
    /// Cargo finished without producing a library. The report holds what
    /// rustc said and `stderr` what Cargo itself wrote.
    Failed {
        report: Report,
        stderr: String,
    },
    /// The machine lacks what a build needs; nothing was built.
    Environment(Vec<Finding>),
}

impl From<Refusal> for StoreError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Lacks(findings) => Self::Environment(findings),
            Refusal::Failed(failure) => Self::Cargo(failure),
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<Failure> for StoreError {
    fn from(error: Failure) -> Self {
        Self::Cargo(error)
    }
}

/// Which Cargo profile a generation is built with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    Debug,
    Release,
}

impl Profile {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Release => "release",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        [Self::Debug, Self::Release]
            .into_iter()
            .find(|held| held.name() == name)
    }
}

/// A verified generation: it can only be made by reading one from a store.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Generation {
    directory: PathBuf,
    library: PathBuf,
    manifest: Manifest,
    /// Keeps a later build from removing what is being used.
    _held: prune::Hold,
}

impl Generation {
    /// Read generation `number` from `directory` and check every byte of it.
    pub(crate) fn read_verified(directory: PathBuf, number: u64) -> io::Result<Self> {
        let manifest = Manifest::read(&directory, number)?;
        manifest.check_files(&directory, false)?;
        Ok(Self {
            _held: prune::Hold::of(&directory.join(&manifest.library.name))?,
            library: directory.join(&manifest.library.name),
            directory,
            manifest,
        })
    }

    pub fn number(&self) -> u64 {
        self.manifest.number
    }

    pub fn library(&self) -> &Path {
        &self.library
    }

    pub fn profile(&self) -> Profile {
        self.manifest.profile
    }

    pub fn identity(&self) -> &str {
        &self.manifest.identity
    }

    pub(crate) fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The library and its symbols are still the files that were published.
    pub fn verify(&self) -> io::Result<()> {
        let held = Self::read_verified(self.directory.clone(), self.number())?;
        if held != *self {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a generation that was rewritten",
            ));
        }
        Ok(())
    }
}

/// How long the parts of one build took. A part that did not happen is absent.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Spent {
    /// Checking the environment, writing the crate and looking for a
    /// generation to reuse.
    pub prepare: Duration,
    /// Cargo's build; absent when a generation was reused.
    pub cargo: Option<Duration>,
    /// Loading the library in the engine and, for a new one, publishing it.
    pub proof: Option<Duration>,
}

#[derive(Debug)]
pub struct Built {
    pub generation: Generation,
    pub report: Report,
    /// Whether an identical source had already produced this generation.
    pub reused: bool,
    pub spent: Spent,
}

pub struct Store {
    root: PathBuf,
    retained: Vec<PathBuf>,
    /// The engine executable the bindings are generated from, when the caller
    /// names one; otherwise the environment decides, as for any Cargo build.
    engine: Option<PathBuf>,
    /// The project whose handwritten modules go into the game library.
    project: Option<PathBuf>,
}

const LOCK: &str = "store.lock";
/// Held by the one build that writes crates and fills the build directory.
const BUILD_LOCK: &str = "build.lock";
/// The dependencies of every generated crate, resolved once and shipped: no
/// build resolves its own.
pub(crate) const APPROVED_LOCK: &str = include_str!("environment/approved.lock");
/// The same for a crate that links the cores: they are packages of its own
/// folder, and the registry holds the same crates as before.
const CORES_LOCK: &str = include_str!("environment/approved_cores.lock");

/// Whether `lock` is one of the two the installation approves.
pub(crate) fn approved(lock: &[u8]) -> bool {
    lock == APPROVED_LOCK.as_bytes() || lock == CORES_LOCK.as_bytes()
}

/// The lock a generated crate is built with.
pub(crate) fn lock_of(generated: &compiler::Generated) -> &'static str {
    if generated.cores.is_empty() {
        APPROVED_LOCK
    } else {
        CORES_LOCK
    }
}

/// The number of a generation directory or of its staging.
fn number_of(entry: &fs::DirEntry) -> Option<u64> {
    let name = entry.file_name();
    let name = name.to_str()?;
    match name.strip_suffix(".tmp") {
        Some(staged) => manifest::canonical(staged),
        None => manifest::canonical(name),
    }
}

pub(crate) fn lock_file(path: PathBuf) -> io::Result<File> {
    if paths::present(&path)? {
        paths::ordinary(&path, false)?;
    }
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
}

fn try_lock(path: PathBuf) -> io::Result<Option<File>> {
    let file = lock_file(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

impl Store {
    /// Build against the engine at `engine` instead of the one the environment
    /// names. The engine bytes contribute to the generation identity.
    #[must_use]
    pub fn with_engine(mut self, engine: PathBuf) -> Self {
        self.engine = Some(engine);
        self
    }

    /// Build the handwritten modules of the project at `project`, in its
    /// [`MODULES`](crate::MODULES) folder, into the game library.
    #[must_use]
    pub fn with_project(mut self, project: &Path) -> Self {
        self.project = Some(project.to_path_buf());
        self
    }

    /// Open the store at `root`, discarding what an interrupted publication of
    /// its own left behind, only when nobody is building or publishing.
    pub fn open(root: &Path) -> Result<Self, StoreError> {
        fs::create_dir_all(root)?;
        // Cargo records files by their canonical path, and so do the symbols of
        // what it builds; keep the root in the same spelling.
        let root = paths::presentation(fs::canonicalize(root)?);
        for directory in ["crates", "generations", "target"] {
            paths::descend(&root, directory)?;
        }
        let mut store = Self {
            root,
            engine: None,
            project: None,
            retained: Vec::new(),
        };
        if let Some(_building) = try_lock(store.root.join(BUILD_LOCK))?
            && let Some(_publishing) = try_lock(store.root.join(LOCK))?
        {
            store.discard_staging()?;
        }
        Ok(store)
    }

    /// Unrecognized staging entries deliberately left untouched on open.
    pub fn retained(&self) -> &[PathBuf] {
        &self.retained
    }

    /// Remove the staging directories this store marked. Anything else stays
    /// where it is and keeps its number.
    fn discard_staging(&mut self) -> io::Result<()> {
        for entry in fs::read_dir(self.root.join("generations"))? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(number) = number_of(&entry) else {
                continue;
            };
            let path = entry.path();
            let temporary = name.to_str().is_some_and(|file| file.ends_with(".tmp"));
            if paths::ordinary(&path, true).is_err() {
                self.retained.push(path);
                continue;
            }
            let proof = path.join(manifest::MARKER);
            match paths::read(&proof, manifest::STAGING.len() as u64) {
                Ok(None) if !temporary => continue,
                Ok(Some(bytes)) if bytes.as_slice() == manifest::STAGING => {}
                _ => {
                    self.retained.push(path);
                    continue;
                }
            }
            if temporary {
                let library = manifest::library_name(number);
                let mut known = true;
                for child in fs::read_dir(&path)? {
                    let child = child?;
                    let leaf = child.file_name();
                    let allowed = leaf == manifest::MARKER
                        || leaf == manifest::FILE
                        || leaf == manifest::SYMBOLS
                        || leaf == library.as_str();
                    known &= allowed && paths::ordinary(&child.path(), false).is_ok();
                }
                if known {
                    fs::remove_dir_all(&path)?;
                } else {
                    self.retained.push(path);
                }
            } else if let Ok(found) = Manifest::read(&path, number)
                && found.check_files(&path, true).is_ok()
            {
                // A rename succeeded but the final marker removal was interrupted.
                // No receipt is issued here.
                fs::remove_file(proof)?;
            } else {
                self.retained.push(path);
            }
        }
        Ok(())
    }

    /// The right to publish and to activate, held until the returned file is
    /// dropped. The system releases it when the process ends, however it ends.
    pub(crate) fn exclusive(&self) -> io::Result<File> {
        let file = lock_file(self.root.join(LOCK))?;
        file.lock()?;
        Ok(file)
    }

    fn directory(&self, number: u64) -> PathBuf {
        self.root.join("generations").join(number.to_string())
    }

    /// Generation `number` of this store, verified.
    pub(crate) fn read(&self, number: u64) -> io::Result<Generation> {
        Generation::read_verified(self.directory(number), number)
    }

    /// The numbers of the published generations whose manifest claims
    /// `identity`, newest first. A cheap look; nothing is trusted from it.
    fn claiming(&self, identity: &str) -> io::Result<Vec<u64>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(self.root.join("generations"))? {
            let entry = entry?;
            let Some(number) = entry.file_name().to_str().and_then(manifest::canonical) else {
                continue;
            };
            let claims = Manifest::read(&entry.path(), number);
            if claims.is_ok_and(|held| held.identity == identity) {
                found.push(number);
            }
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        Ok(found)
    }

    /// The number after every number in use, finished or not.
    pub(crate) fn next_number(&self) -> Result<u64, StoreError> {
        let mut last = 0;
        for entry in fs::read_dir(self.root.join("generations"))? {
            if let Some(number) = number_of(&entry?) {
                last = last.max(number);
            }
        }
        last.checked_add(1)
            .ok_or(StoreError::Refused("the generation numbers are exhausted"))
    }

    /// The directory the generated crate is written to when it is built with
    /// `profile`. Debug symbols name its files by this path, whichever build
    /// they are of.
    pub fn crate_dir(&self, profile: Profile) -> PathBuf {
        self.root.join("crates").join(profile.name())
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => out.write_str(&error.to_string()),
            Self::Refused(reason) => out.write_str(reason),
            Self::Manifest(said) | Self::Modules(said) => out.write_str(said),
            Self::Rejected(said) => {
                out.write_str("the engine did not accept the built library\n")?;
                out.write_str(said)
            }
            Self::Environment(findings) => {
                out.write_str("this machine cannot build the game library")?;
                for finding in findings {
                    out.write_str("\n")?;
                    out.write_str(&finding.detail)?;
                }
                Ok(())
            }
            Self::Cargo(Failure::Cancelled) => out.write_str("the build was cancelled"),
            Self::Cargo(Failure::Process(error)) => out.write_str(&error.to_string()),
            Self::Failed { report, stderr } => {
                out.write_str("the generated crate did not build\n")?;
                for found in &report.diagnostics {
                    out.write_str(&found.rendered)?;
                }
                if report.incomplete {
                    out.write_str("[diagnostics truncated]\n")?;
                }
                out.write_str(stderr)
            }
        }
    }
}

impl std::error::Error for StoreError {}
