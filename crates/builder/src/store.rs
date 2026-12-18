//! Generations of built libraries on disk.
//!
//! A generation is complete or it does not exist: its files are written
//! under a temporary name and the directory is renamed only when the last
//! file is in place. Activation is one atomic rename of a pointer file, so
//! a crash leaves either the previous generation active or the new one,
//! and a failed build never touches the active one.

use crate::report::Report;
use crate::run::{Failure, run};
use compiler::Generated;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Cargo(Failure),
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
}

const COMPLETE: &str = "complete";
const IDENTITY: &str = "identity";

/// FNV-1a over every file path and text: the identity of a source.
fn identity(generated: &Generated, profile: Profile) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes.iter().chain(&[0]) {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(match profile {
        Profile::Debug => b"debug",
        Profile::Release => b"release",
    });
    for file in &generated.files {
        feed(file.path.as_bytes());
        feed(file.text.as_bytes());
    }
    hash
}

fn hex(value: u64) -> String {
    let mut out = String::new();
    for shift in (0..16).rev() {
        let nibble = ((value >> (shift * 4)) & 0xf) as u32;
        out.extend(char::from_digit(nibble, 16));
    }
    out
}

fn number_of(entry: &fs::DirEntry) -> Option<u64> {
    entry.file_name().to_str()?.parse().ok()
}

impl Store {
    /// Open the store at `root`, discarding what an interrupted publication
    /// left behind.
    pub fn open(root: &Path) -> Result<Self, StoreError> {
        for directory in ["crates", "generations"] {
            fs::create_dir_all(root.join(directory))?;
        }
        for entry in fs::read_dir(root.join("generations"))? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().ends_with(".tmp") {
                fs::remove_dir_all(entry.path())?;
            }
        }
        // Cargo records files by their canonical path, and so do the symbols of
        // what it builds; keep the root in the same spelling.
        let canonical = fs::canonicalize(root)?;
        let text = canonical.to_string_lossy();
        let root = match text.strip_prefix(r"\\?\") {
            Some(plain) => PathBuf::from(plain),
            None => canonical.clone(),
        };
        Ok(Self { root })
    }

    fn generations(&self) -> Result<Vec<Generation>, StoreError> {
        let mut found = Vec::new();
        for entry in fs::read_dir(self.root.join("generations"))? {
            let entry = entry?;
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

    fn read(&self, number: u64) -> Result<Option<Generation>, StoreError> {
        let directory = self.root.join("generations").join(number.to_string());
        if !directory.join(COMPLETE).is_file() {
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

    pub fn activate(&self, generation: &Generation) -> Result<(), StoreError> {
        let staged = self.root.join("active.tmp");
        fs::write(&staged, generation.number.to_string())?;
        fs::rename(staged, self.root.join("active"))?;
        Ok(())
    }

    fn write(&self, generated: &Generated, hash: u64) -> Result<PathBuf, StoreError> {
        let directory = self.root.join("crates").join(hex(hash));
        for file in &generated.files {
            let path = directory.join(&file.path);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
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
            .join(hex(identity(generated, profile)))
    }

    /// Build `generated` and keep the result as a new, complete generation.
    /// The generation is not activated: that is the caller's decision.
    pub fn build(
        &self,
        generated: &Generated,
        profile: Profile,
        cancel: &AtomicBool,
    ) -> Result<Built, StoreError> {
        let hash = identity(generated, profile);
        let wanted = hex(hash);
        for generation in self.generations()? {
            let held = self
                .root
                .join("generations")
                .join(generation.number.to_string());
            let same = fs::read_to_string(held.join(IDENTITY)).is_ok_and(|text| text == wanted);
            if same {
                return Ok(Built {
                    generation,
                    report: Report::default(),
                    reused: true,
                });
            }
        }
        let directory = self.write(generated, hash)?;
        let target = self.root.join("target");
        if !directory.join("Cargo.lock").is_file() {
            // The one deliberate resolution of the generated crate: later
            // builds are `--locked` against this file.
            let locked = run(
                &directory,
                &target,
                &["generate-lockfile", "--offline"],
                cancel,
            )?;
            if !locked.stderr.is_empty() && !directory.join("Cargo.lock").is_file() {
                return Err(StoreError::Failed {
                    report: locked.report,
                    stderr: locked.stderr,
                });
            }
        }
        let mut arguments = vec!["build", "--locked", "--message-format=json"];
        if profile == Profile::Release {
            arguments.push("--release");
        }
        let built = run(&directory, &target, &arguments, cancel)?;
        let Some(artifact) = built
            .report
            .library
            .clone()
            .filter(|_| built.report.success)
        else {
            return Err(StoreError::Failed {
                report: built.report,
                stderr: built.stderr,
            });
        };
        let generation = self.publish(&artifact, &wanted)?;
        Ok(Built {
            generation,
            report: built.report,
            reused: false,
        })
    }

    fn publish(&self, artifact: &Path, wanted: &str) -> Result<Generation, StoreError> {
        let number = self.generations()?.last().map_or(1, |last| last.number + 1);
        let generations = self.root.join("generations");
        let staging = generations.join([number.to_string(), ".tmp".into()].concat());
        fs::create_dir_all(&staging)?;
        let extension = artifact
            .extension()
            .map_or_else(String::new, |held| held.to_string_lossy().into_owned());
        let name = ["frameworks_game_", &number.to_string(), ".", &extension].concat();
        fs::copy(artifact, staging.join(&name))?;
        // The debug symbols belong to the library they were made with; keeping
        // them beside it is what lets a generation be debugged later, after
        // newer builds have replaced the files Cargo keeps.
        let symbols = artifact.with_extension("pdb");
        if symbols.is_file()
            && let Some(held) = symbols.file_name()
        {
            fs::copy(&symbols, staging.join(held))?;
        }
        fs::write(staging.join(IDENTITY), wanted)?;
        fs::write(staging.join(COMPLETE), b"")?;
        let kept = generations.join(number.to_string());
        fs::rename(&staging, &kept)?;
        Ok(Generation {
            number,
            library: kept.join(name),
        })
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => out.write_str(&error.to_string()),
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
