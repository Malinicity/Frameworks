//! Generations of built libraries on disk.
//!
//! A generation is complete or it does not exist: its files are written
//! under a temporary name and the directory is renamed only when the last
//! file is in place. Activation is one atomic rename of a pointer file, so
//! a crash leaves either the previous generation active or the new one,
//! and a failed build never touches the active one.

use crate::environment;
use crate::manifest::{self, Fnv, hex};
use crate::report::Report;
use crate::run::{Failure, run};
use compiler::Generated;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Cargo(Failure),
    /// Something the store will not do: a path that leaves its directory.
    Refused(&'static str),
    /// Cargo finished without producing a library. The report holds what
    /// rustc said and `stderr` what Cargo itself wrote.
    Failed {
        report: Report,
        stderr: String,
    },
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Generation {
    pub number: u64,
    pub library: PathBuf,
}

#[derive(Debug)]
pub struct Built {
    pub generation: Generation,
    pub report: Report,
    /// Whether an identical source had already produced this generation.
    pub reused: bool,
}

/// Which Cargo profile a generation is built with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    Debug,
    Release,
}

pub struct Store {
    root: PathBuf,
    /// The engine executable the bindings are generated from, when the caller
    /// names one; otherwise the environment decides, as for any Cargo build.
    engine: Option<PathBuf>,
}

const LOCK: &str = "store.lock";

impl Profile {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Debug => b"debug",
            Self::Release => b"release",
        }
    }
}

/// The identity of a source: what the directory of its crate is named by,
/// and so what the debug symbols of its library say about their files.
fn source_identity(generated: &Generated, profile: Profile) -> u64 {
    let mut hash = Fnv::new();
    hash.field(profile.name());
    for file in &generated.files {
        hash.field(file.path.as_bytes());
        hash.field(file.text.as_bytes());
    }
    hash.finish()
}

/// The identity of a build: the source, the lockfile that fixes its
/// dependencies, and the toolchain, engine and options it is built with.
pub(crate) fn identity(source: u64, lock: &str, environment: &str) -> String {
    let mut hash = Fnv::new();
    hash.field(hex(source).as_bytes());
    hash.field(lock.as_bytes());
    hash.field(environment.as_bytes());
    hex(hash.finish())
}

fn number_of(entry: &fs::DirEntry) -> Option<u64> {
    let name = entry.file_name();
    let name = name.to_str()?;
    match name.strip_suffix(".tmp") {
        Some(staged) => staged.parse().ok(),
        None => name.parse().ok(),
    }
}

impl Generation {
    /// The library and its symbols are the files of the build: sizes and
    /// checksums match the manifest written when it was published.
    pub fn verify(&self) -> io::Result<()> {
        let directory = self
            .library
            .parent()
            .ok_or_else(|| io::Error::other("a library without a directory"))?;
        manifest::check(directory, true)
    }
}

impl Store {
    /// Build against the engine at `engine` instead of the one the environment
    /// names. The path belongs to the identity of what is built: another
    /// engine is another generation.
    #[must_use]
    pub fn with_engine(mut self, engine: PathBuf) -> Self {
        self.engine = Some(engine);
        self
    }

    /// Open the store at `root`, discarding what an interrupted publication
    /// left behind. Only when no other process is publishing: what a live
    /// publication holds in staging is not left behind.
    pub fn open(root: &Path) -> Result<Self, StoreError> {
        for directory in ["crates", "generations"] {
            fs::create_dir_all(root.join(directory))?;
        }
        // Cargo records files by their canonical path, and so do the symbols of
        // what it builds; keep the root in the same spelling.
        let canonical = fs::canonicalize(root)?;
        let text = canonical.to_string_lossy();
        let root = match text.strip_prefix(r"\\?\") {
            Some(plain) => PathBuf::from(plain),
            None => canonical.clone(),
        };
        let store = Self { root, engine: None };
        if let Some(_publishing) = store.try_exclusive()? {
            for entry in fs::read_dir(store.root.join("generations"))? {
                let entry = entry?;
                if entry.file_name().to_string_lossy().ends_with(".tmp") {
                    fs::remove_dir_all(entry.path())?;
                }
            }
        }
        Ok(store)
    }

    fn lock_file(&self) -> io::Result<File> {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(self.root.join(LOCK))
    }

    /// The right to publish, held until the returned file is dropped. The
    /// system releases it when the process ends, however it ends.
    pub(crate) fn exclusive(&self) -> io::Result<File> {
        let file = self.lock_file()?;
        file.lock()?;
        Ok(file)
    }

    fn try_exclusive(&self) -> io::Result<Option<File>> {
        let file = self.lock_file()?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    fn generations(&self) -> Result<Vec<Generation>, StoreError> {
        let mut found = Vec::new();
        for entry in fs::read_dir(self.root.join("generations"))? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().ends_with(".tmp") {
                continue;
            }
            let Some(number) = number_of(&entry) else {
                continue;
            };
            if let Some(generation) = self.read(number)? {
                found.push(generation);
            }
        }
        found.sort_by_key(|generation| generation.number);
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
        Ok(last + 1)
    }

    fn read(&self, number: u64) -> Result<Option<Generation>, StoreError> {
        let directory = self.root.join("generations").join(number.to_string());
        if manifest::check(&directory, false).is_err() {
            return Ok(None);
        }
        for entry in fs::read_dir(&directory)? {
            let path = entry?.path();
            let wanted = ["frameworks_game_", &number.to_string()].concat();
            let named = path
                .file_stem()
                .is_some_and(|stem| stem.to_string_lossy() == wanted);
            if named {
                return Ok(Some(Generation {
                    number,
                    library: path,
                }));
            }
        }
        Ok(None)
    }

    /// The generation that is active: the one the pointer names, or when
    /// that one is gone, the newest complete generation.
    pub fn active(&self) -> Result<Option<Generation>, StoreError> {
        let pointer = fs::read_to_string(self.root.join("active")).ok();
        let named = pointer.and_then(|text| text.trim().parse().ok());
        if let Some(number) = named
            && let Some(found) = self.read(number)?
        {
            return Ok(Some(found));
        }
        Ok(self.generations()?.pop())
    }

    /// Make `generation` the active one, after checking that it is whole.
    pub fn activate(&self, generation: &Generation) -> Result<(), StoreError> {
        generation.verify()?;
        let staged = self.root.join("active.tmp");
        fs::write(&staged, generation.number.to_string())?;
        fs::rename(staged, self.root.join("active"))?;
        Ok(())
    }

    /// Write the generated files under the directory of their crate. A file
    /// goes where its path says only when the path is relative, names no
    /// parent, and what it resolves to is inside the directory: a directory
    /// that was replaced by a link or a junction is refused, not followed.
    fn write(&self, generated: &Generated, source: u64) -> Result<PathBuf, StoreError> {
        let directory = self.root.join("crates").join(hex(source));
        fs::create_dir_all(&directory)?;
        let inside = fs::canonicalize(&directory)?;
        for file in &generated.files {
            let relative = Path::new(&file.path);
            let plain = relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
            if !plain || file.path.is_empty() {
                return Err(StoreError::Refused("a generated file outside its crate"));
            }
            let path = directory.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
                if !fs::canonicalize(parent)?.starts_with(&inside) {
                    return Err(StoreError::Refused("a generated file outside its crate"));
                }
            }
            fs::write(path, &file.text)?;
        }
        Ok(directory)
    }

    /// The directory the generated crate of `generated` is written to when it
    /// is built with `profile`. Debug symbols name its files by this path.
    pub fn crate_dir(&self, generated: &Generated, profile: Profile) -> PathBuf {
        self.root
            .join("crates")
            .join(hex(source_identity(generated, profile)))
    }

    /// Build `generated` and keep the result as a new, complete generation.
    /// The generation is not activated: that is the caller's decision.
    pub fn build(
        &self,
        generated: &Generated,
        profile: Profile,
        cancel: &AtomicBool,
    ) -> Result<Built, StoreError> {
        let source = source_identity(generated, profile);
        let directory = self.write(generated, source)?;
        let target = self.root.join("target");
        if !directory.join("Cargo.lock").is_file() {
            // The one deliberate resolution of the generated crate: later
            // builds are `--locked` against this file.
            let locked = run(
                &directory,
                &target,
                &["generate-lockfile", "--offline"],
                self.engine.as_deref(),
                cancel,
            )?;
            if !locked.exited || !directory.join("Cargo.lock").is_file() {
                return Err(StoreError::Failed {
                    report: locked.report,
                    stderr: locked.stderr,
                });
            }
        }
        let lock = fs::read_to_string(directory.join("Cargo.lock"))?;
        let wanted = identity(
            source,
            &lock,
            &environment::fingerprint(&directory, self.engine.as_deref())?,
        );
        for generation in self.generations()? {
            let held = manifest::identity(generation_dir(&generation)?);
            if held.is_ok_and(|text| text == wanted) && generation.verify().is_ok() {
                return Ok(Built {
                    generation,
                    report: Report::default(),
                    reused: true,
                });
            }
        }
        let mut arguments = vec!["build", "--locked", "--message-format=json"];
        if profile == Profile::Release {
            arguments.push("--release");
        }
        let built = run(
            &directory,
            &target,
            &arguments,
            self.engine.as_deref(),
            cancel,
        )?;
        // The process, its own final message and the artifact must agree.
        let Some(artifact) = built
            .report
            .library
            .clone()
            .filter(|_| built.report.success && built.exited)
        else {
            return Err(StoreError::Failed {
                report: built.report,
                stderr: built.stderr,
            });
        };
        if !fs::canonicalize(&artifact)?.starts_with(fs::canonicalize(&target)?) {
            return Err(StoreError::Refused("a library outside the build directory"));
        }
        let generation = self.publish(&artifact, &wanted)?;
        Ok(Built {
            generation,
            report: built.report,
            reused: false,
        })
    }

    fn publish(&self, artifact: &Path, wanted: &str) -> Result<Generation, StoreError> {
        let _alone = self.exclusive()?;
        let number = self.next_number()?;
        let generations = self.root.join("generations");
        let staging = generations.join([number.to_string(), ".tmp".into()].concat());
        fs::create_dir_all(&staging)?;
        let extension = artifact
            .extension()
            .map_or_else(String::new, |held| held.to_string_lossy().into_owned());
        let name = ["frameworks_game_", &number.to_string(), ".", &extension].concat();
        fs::copy(artifact, staging.join(&name))?;
        let mut names = vec![name.clone()];
        // The debug symbols belong to the library they were made with; keeping
        // them beside it is what lets a generation be debugged later, after
        // newer builds have replaced the files Cargo keeps.
        let symbols = artifact.with_extension("pdb");
        if symbols.is_file()
            && let Some(held) = symbols.file_name()
        {
            fs::copy(&symbols, staging.join(held))?;
            names.push(held.to_string_lossy().into_owned());
        }
        let text = manifest::describe(&staging, wanted, &names)?;
        fs::write(staging.join(manifest::FILE), text)?;
        let kept = generations.join(number.to_string());
        fs::rename(&staging, &kept)?;
        Ok(Generation {
            number,
            library: kept.join(name),
        })
    }
}

fn generation_dir(generation: &Generation) -> io::Result<&Path> {
    generation
        .library
        .parent()
        .ok_or_else(|| io::Error::other("a library without a directory"))
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => out.write_str(&error.to_string()),
            Self::Refused(reason) => out.write_str(reason),
            Self::Cargo(Failure::Cancelled) => out.write_str("the build was cancelled"),
            Self::Cargo(Failure::Process(error)) => out.write_str(&error.to_string()),
            Self::Failed { report, stderr } => {
                out.write_str("the generated crate did not build\n")?;
                for found in &report.diagnostics {
                    out.write_str(&found.rendered)?;
                }
                out.write_str(stderr)
            }
        }
    }
}

impl std::error::Error for StoreError {}
