//! Writing a generated crate, building it and publishing the result.

use super::{
    APPROVED_LOCK, BUILD_LOCK, Built, Generation, Profile, Spent, Store, StoreError, lock_file,
};
use crate::environment::{BuildEnvironment, TARGET};
use crate::manifest::{self, Manifest, Part, hex};
use crate::paths;
use crate::probe;
use crate::report::Report;
use crate::run::{Failure, run};
use compiler::{Fnv, Generated};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

fn checkpoint(cancel: &AtomicBool) -> Result<(), StoreError> {
    if cancel.load(Ordering::Acquire) {
        Err(StoreError::Cargo(Failure::Cancelled))
    } else {
        Ok(())
    }
}

fn await_build_lock(file: &File, cancel: &AtomicBool) -> Result<(), StoreError> {
    loop {
        checkpoint(cancel)?;
        match file.try_lock() {
            Ok(()) => return checkpoint(cancel),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
}

/// The identity of a build: what it means, what it must register, with which
/// profile, dependencies, toolchain, engine and options.
pub(crate) fn identity(
    semantic: u64,
    contract: u64,
    profile: Profile,
    lock: &[u8],
    environment: &str,
) -> String {
    let mut hash = Fnv::new();
    hash.number(u128::from(semantic));
    hash.number(u128::from(contract));
    hash.blob(profile.name().as_bytes());
    hash.blob(lock);
    hash.blob(environment.as_bytes());
    hex(hash.finish())
}

/// What a build is made from, whatever its profile: an installation offers the
/// libraries of both profiles together only while they say the same.
fn sources_identity(semantic: u64, contract: u64, lock: &[u8], environment: &str) -> String {
    let mut hash = Fnv::new();
    hash.number(u128::from(semantic));
    hash.number(u128::from(contract));
    hash.blob(lock);
    hash.blob(environment.as_bytes());
    hex(hash.finish())
}

/// Whether `path` is one a generated crate may hold.
fn allowed(path: &str) -> bool {
    if path == "Cargo.toml" {
        return true;
    }
    let Some(stem) = path
        .strip_prefix("src/")
        .and_then(|name| name.strip_suffix(".rs"))
    else {
        return false;
    };
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let first = stem
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    first && stem.chars().all(word)
}

/// Check the whole list before the first byte is written.
fn validate(generated: &Generated) -> Result<(), StoreError> {
    let mut seen = BTreeSet::new();
    for file in &generated.files {
        if !allowed(&file.path) || paths::plain(Path::new(&file.path)).is_err() {
            return Err(StoreError::Refused("a generated file outside its crate"));
        }
        if !seen.insert(file.path.to_ascii_lowercase()) {
            return Err(StoreError::Refused("two generated files of one name"));
        }
    }
    let complete = compiler::SOURCES
        .iter()
        .all(|wanted| generated.files.iter().any(|file| file.path == *wanted));
    if !complete {
        return Err(StoreError::Refused("a generated crate with files missing"));
    }
    Ok(())
}

/// A link where a directory or a file belongs is refused, never followed.
/// Returns whether anything is there.
fn managed(path: &Path, directory: bool) -> Result<bool, StoreError> {
    if !paths::present(path)? {
        return Ok(false);
    }
    paths::ordinary(path, directory)
        .map_err(|_| StoreError::Refused("a link in the path of the generated crate"))?;
    Ok(true)
}

/// Whether the crate at `directory` holds nothing but files a generated crate
/// has. One that has something else was altered by someone.
fn ours(directory: &Path, files: &BTreeMap<&str, &str>) -> Result<bool, StoreError> {
    let mut clean = true;
    let folders = [
        (directory.to_path_buf(), ""),
        (directory.join("src"), "src/"),
    ];
    for (folder, prefix) in folders {
        if !managed(&folder, true)? {
            continue;
        }
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let name = [prefix, &entry.file_name().to_string_lossy()].concat();
            if name == "src" {
                managed(&entry.path(), true)?;
                continue;
            }
            managed(&entry.path(), false)?;
            clean &= name == "Cargo.lock" || files.contains_key(name.as_str());
        }
    }
    Ok(clean)
}

/// Make the sources about to be built the newest files there are: Cargo tells
/// what it has built from what it has to build only by their age.
fn freshen(directory: &Path, generated: &Generated) -> io::Result<()> {
    let now = SystemTime::now();
    for file in &generated.files {
        let held = File::options()
            .write(true)
            .open(directory.join(&file.path))?;
        held.set_modified(now)?;
    }
    Ok(())
}

impl Store {
    /// Write the generated files in the one directory of their profile, in the
    /// place of those of the last build. The compiler of Rust keeps what it
    /// worked out for a crate by where the crate is: one that moved is compiled
    /// whole again. A directory with files of others is set aside.
    fn write(&self, generated: &Generated, profile: Profile) -> Result<PathBuf, StoreError> {
        let crates = self.root.join("crates");
        if !managed(&crates, true)? {
            return Err(StoreError::Refused("the store has no crate directory"));
        }
        let directory = crates.join(profile.name());
        let files: BTreeMap<&str, &str> = generated
            .files
            .iter()
            .map(|file| (file.path.as_str(), file.text.as_str()))
            .collect();
        if managed(&directory, true)? && !ours(&directory, &files)? {
            fs::rename(&directory, paths::sibling(&directory)?)?;
        }
        let lock = directory.join("Cargo.lock");
        if managed(&directory, true)?
            && managed(&lock, false)?
            && fs::read(&lock)? != APPROVED_LOCK.as_bytes()
        {
            fs::rename(&directory, paths::sibling(&directory)?)?;
            return Err(StoreError::Refused(
                "the generated crate held a lockfile that is not the approved one; it was set aside",
            ));
        }
        paths::descend(&crates, profile.name())?;
        paths::descend(&directory, "src")?;
        if !managed(&lock, false)? {
            paths::new_file(&lock, APPROVED_LOCK.as_bytes())?;
        }
        for (name, text) in files {
            let path = directory.join(name);
            if managed(&path, false)? {
                if fs::read(&path)? == text.as_bytes() {
                    continue;
                }
                fs::remove_file(&path)?;
            }
            paths::new_file(&path, text.as_bytes())?;
        }
        Ok(directory)
    }

    /// Build `generated` and keep the result as a new, complete generation.
    /// The generation is not activated: that is the caller's decision.
    pub fn build(
        &self,
        generated: &Generated,
        profile: Profile,
        cancel: &AtomicBool,
    ) -> Result<Built, StoreError> {
        let started = Instant::now();
        validate(generated)?;
        let rows = probe::rows(&generated.api)?;
        checkpoint(cancel)?;
        let lock = lock_file(self.root.join(BUILD_LOCK))?;
        await_build_lock(&lock, cancel)?;

        let directory = self.write(generated, profile)?;
        checkpoint(cancel)?;
        let environment =
            BuildEnvironment::capture(&directory, &self.root, self.engine.as_deref(), cancel)?;
        let targets = self.root.join("target");
        let manifest = directory.join("Cargo.lock");
        let held = APPROVED_LOCK.as_bytes();
        let mut contract = Fnv::new();
        contract.blob(rows.as_bytes());
        let contract = contract.finish();
        let sources = sources_identity(generated.identity(), contract, held, &environment.text);
        let wanted = identity(
            generated.identity(),
            contract,
            profile,
            held,
            &environment.text,
        );
        for number in self.claiming(&wanted)? {
            checkpoint(cancel)?;
            // A damaged candidate is not accepted; it is built again.
            let Ok(generation) = self.read(number) else {
                continue;
            };
            let proving = Instant::now();
            let loaded = self.check_load(
                generation.manifest(),
                generation.library(),
                &environment,
                &rows,
                cancel,
            );
            match loaded {
                Ok(()) => {
                    let spent = Spent {
                        prepare: proving.duration_since(started),
                        cargo: None,
                        proof: Some(proving.elapsed()),
                    };
                    return Ok(Built {
                        generation,
                        report: Report::default(),
                        reused: true,
                        spent,
                    });
                }
                // Rejected bytes are never accepted; they are built again.
                Err(StoreError::Rejected(_)) => {}
                Err(error) => return Err(error),
            }
        }

        // Bindings and objects made against other tools are never reused.
        let mut shared = Fnv::new();
        shared.blob(environment.text.as_bytes());
        shared.blob(held);
        let target = targets.join(hex(shared.finish()));
        managed(&target, true)?;
        let mut arguments = vec![
            "build",
            "--locked",
            "--offline",
            "--target",
            TARGET,
            "--message-format=json",
        ];
        if profile == Profile::Release {
            arguments.push("--release");
        }
        checkpoint(cancel)?;
        freshen(&directory, generated)?;
        let compiling = Instant::now();
        let built = run(environment.command(&target, &arguments), cancel)?;
        let compiled = Instant::now();
        // The process, its own final message and the artifact must agree.
        let proven = built.report.success && built.exited && !built.report.incomplete;
        let Some(artifact) = built.report.library.clone().filter(|_| proven) else {
            return Err(StoreError::Failed {
                report: built.report,
                stderr: built.stderr,
            });
        };
        if !fs::canonicalize(&artifact)?.starts_with(fs::canonicalize(&target)?) {
            return Err(StoreError::Refused("a library outside the build directory"));
        }
        if fs::read(&manifest)? != held || !environment.unchanged() {
            return Err(StoreError::Refused(
                "the engine or the build options changed while Cargo ran",
            ));
        }
        let description = Manifest {
            number: 0,
            identity: wanted,
            engine: environment.engine.text(),
            api: hex(contract),
            profile,
            sources: Some(sources),
            library: Part {
                name: String::new(),
                size: 0,
                sum: 0,
            },
            symbols: None,
        };
        let generation = self.publish(&artifact, description, &environment, &rows, cancel)?;
        let spent = Spent {
            prepare: compiling.duration_since(started),
            cargo: Some(compiled.duration_since(compiling)),
            proof: Some(compiled.elapsed()),
        };
        Ok(Built {
            generation,
            report: built.report,
            reused: false,
            spent,
        })
    }

    /// Load a copy of the library in the engine it was built against.
    fn check_load(
        &self,
        description: &Manifest,
        library: &Path,
        environment: &BuildEnvironment,
        rows: &str,
        cancel: &AtomicBool,
    ) -> Result<(), StoreError> {
        checkpoint(cancel)?;
        let held = &description.library;
        let sum = (held.size, held.sum);
        probe::verify(&self.root, library, sum, &environment.engine, rows, cancel)?;
        checkpoint(cancel)
    }

    /// Reserve a number and copy the artifact into its marked staging.
    fn stage(&self, artifact: &Path, description: &mut Manifest) -> Result<PathBuf, StoreError> {
        let _alone = self.exclusive()?;
        let number = self.next_number()?;
        let generations = self.root.join("generations");
        let staging = generations.join([number.to_string(), ".tmp".into()].concat());
        fs::create_dir(&staging)?;
        paths::new_file(&staging.join(manifest::MARKER), manifest::STAGING)?;
        let library = manifest::library_name(number);
        paths::ordinary(artifact, false)?;
        fs::copy(artifact, staging.join(&library))?;
        description.number = number;
        description.library = Part::of(&staging, library)?;
        // The debug symbols belong to the library they were made with; keeping
        // them is what lets a generation be debugged after newer builds have
        // replaced the files Cargo keeps.
        let symbols = artifact.with_extension("pdb");
        if managed(&symbols, false)? {
            fs::copy(&symbols, staging.join(manifest::SYMBOLS))?;
            description.symbols = Some(Part::of(&staging, String::from(manifest::SYMBOLS))?);
        } else if description.profile == Profile::Debug {
            return Err(StoreError::Refused("a debug build without its symbols"));
        }
        paths::new_file(&staging.join(manifest::FILE), description.text().as_bytes())?;
        Ok(staging)
    }

    fn publish(
        &self,
        artifact: &Path,
        mut description: Manifest,
        environment: &BuildEnvironment,
        rows: &str,
        cancel: &AtomicBool,
    ) -> Result<Generation, StoreError> {
        let staging = self.stage(artifact, &mut description)?;
        let number = description.number;
        // The store is not locked while the engine loads the library.
        let mut moved = false;
        let published = (|| {
            let library = staging.join(&description.library.name);
            self.check_load(&description, &library, environment, rows, cancel)?;
            let _alone = self.exclusive()?;
            description.check_files(&staging, true)?;
            checkpoint(cancel)?;
            paths::rename(&staging, &self.directory(number))?;
            moved = true;
            fs::remove_file(self.directory(number).join(manifest::MARKER))?;
            Ok::<Generation, StoreError>(self.read(number)?)
        })();
        if published.is_err() && !moved {
            match fs::remove_dir_all(&staging) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        published
    }
}
