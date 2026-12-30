//! Writing a generated crate, building it and publishing the result.

use super::layout::{freshen, managed, ours, place, validate};
use super::{BUILD_LOCK, Built, Generation, Profile, Spent, Store, StoreError, lock_file, lock_of};
use crate::catalog;
use crate::environment::{BuildEnvironment, TARGET};
use crate::manifest::{self, Manifest, Part, hex};
use crate::modules::Handwritten;
use crate::paths;
use crate::probe;
use crate::report::Report;
use crate::run::{Failure, run};
use compiler::{Fnv, Generated};
use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The root of a generated crate.
const ROOT: &str = "src/lib.rs";

fn checkpoint(cancel: &AtomicBool) -> Result<(), StoreError> {
    if cancel.load(Ordering::Acquire) {
        Err(StoreError::Cargo(Failure::Cancelled))
    } else {
        Ok(())
    }
}

pub(super) fn await_build_lock(file: &File, cancel: &AtomicBool) -> Result<(), StoreError> {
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

impl Store {
    /// Write the generated files in the one directory of their profile, in the
    /// place of those of the last build. The compiler of Rust keeps what it
    /// worked out for a crate by where the crate is: one that moved is compiled
    /// whole again. A directory that is not ours is set aside, as it was.
    fn write(
        &self,
        generated: &Generated,
        profile: Profile,
        handwritten: Option<&Handwritten>,
    ) -> Result<PathBuf, StoreError> {
        let crates = self.root.join("crates");
        if !managed(&crates, true)? {
            return Err(StoreError::Refused("the store has no crate directory"));
        }
        let directory = crates.join(profile.name());
        let mut files: BTreeMap<&str, &str> = generated
            .files
            .iter()
            .chain(&generated.cores)
            .map(|file| (file.path.as_str(), file.text.as_str()))
            .collect();
        // The handwritten modules are named by the root of the crate and stay
        // in their project: nothing of them is copied here.
        let declared = handwritten.map(Handwritten::declarations).transpose()?;
        let library = generated.files.iter().find(|file| file.path == ROOT);
        let root = declared
            .zip(library)
            .map(|(declared, library)| [library.text.as_str(), &declared].concat());
        if let Some(root) = &root {
            files.insert(ROOT, root);
        }
        if managed(&directory, true)? && !ours(&directory, &files)? {
            fs::rename(&directory, paths::sibling(&directory)?)?;
        }
        let lock = directory.join("Cargo.lock");
        let approved = lock_of(generated);
        // The other approved lock is a crate that gained or lost the cores: its
        // lock is put right.
        if managed(&lock, false)? && fs::read(&lock)? != approved.as_bytes() {
            fs::remove_file(&lock)?;
        }
        paths::descend(&crates, profile.name())?;
        paths::descend(&directory, "src")?;
        if !managed(&lock, false)? {
            paths::new_file(&lock, approved.as_bytes())?;
        }
        for (name, text) in files {
            let path = place(&directory, name)?;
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
        // The room of the world is what the settings of the project say.
        let generated = crate::project::limited(self.project.as_deref(), generated)?;
        let generated = generated.as_ref();
        validate(generated)?;
        let rows = probe::rows(&generated.api)?;
        checkpoint(cancel)?;
        let handwritten = self.handwritten(generated, cancel)?;
        let handwritten = handwritten.as_ref();
        let typed = handwritten.map(|_| Handwritten::typed(generated));
        let typed = typed.transpose()?;
        let generated = match &typed {
            Some(made) => made,
            None => generated,
        };
        let lock = lock_file(self.root.join(BUILD_LOCK))?;
        await_build_lock(&lock, cancel)?;

        let directory = self.write(generated, profile, handwritten)?;
        checkpoint(cancel)?;
        let environment =
            BuildEnvironment::capture(&directory, &self.root, self.engine.as_deref(), cancel)?;
        let targets = self.root.join("target");
        let manifest = directory.join("Cargo.lock");
        let held = lock_of(generated).as_bytes();
        let mut contract = Fnv::new();
        contract.blob(rows.as_bytes());
        let contract = contract.finish();
        let semantic = generated.identity();
        let meaning = handwritten.map_or(semantic, |held| held.joined(semantic));
        let sources = sources_identity(meaning, contract, held, &environment.text);
        let wanted = identity(meaning, contract, profile, held, &environment.text);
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

        // Another generation is about to be added: the older ones go first.
        self.prune()?;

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
        let built = run(environment.command(&target, profile, &arguments), cancel)?;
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
        if let Some(handwritten) = handwritten
            && !handwritten.unchanged()?
        {
            return Err(StoreError::Refused(
                "a handwritten module changed while Cargo ran; build again",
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

    /// The handwritten modules this build takes, with their class names
    /// admitted. The library of editor tools takes none.
    fn handwritten(
        &self,
        generated: &Generated,
        cancel: &AtomicBool,
    ) -> Result<Option<Handwritten>, StoreError> {
        let project = self.project.as_deref().filter(|_| !generated.tools);
        let Some(held) = project.map(Handwritten::gather).transpose()?.flatten() else {
            return Ok(None);
        };
        let engine = if held.declares_classes()? {
            let engine = self.engine.as_deref();
            let kept = catalog::stored(&self.root, engine, cancel).filter(|held| held.current);
            Some(match kept {
                Some(kept) => kept.catalog,
                None => catalog::refresh(&self.root, engine, cancel)?,
            })
        } else {
            None
        };
        held.admit(generated, engine.as_ref())?;
        checkpoint(cancel)?;
        Ok(Some(held))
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

    /// Reserve a number and copy the artifact into its marked staging, which
    /// goes again when it cannot be filled.
    fn stage(&self, artifact: &Path, description: &mut Manifest) -> Result<PathBuf, StoreError> {
        let _alone = self.exclusive()?;
        let number = self.next_number()?;
        let generations = self.root.join("generations");
        let staging = generations.join([number.to_string(), ".tmp".into()].concat());
        fs::create_dir(&staging)?;
        if let Err(error) = fill(&staging, number, artifact, description) {
            discard(&staging)?;
            return Err(error);
        }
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
            discard(&staging)?;
        }
        published
    }
}

/// The marker, the library, its symbols and the manifest of generation
/// `number`, in `staging`.
fn fill(
    staging: &Path,
    number: u64,
    artifact: &Path,
    description: &mut Manifest,
) -> Result<(), StoreError> {
    paths::new_file(&staging.join(manifest::MARKER), manifest::STAGING)?;
    let library = manifest::library_name(number);
    paths::ordinary(artifact, false)?;
    fs::copy(artifact, staging.join(&library))?;
    description.number = number;
    description.library = Part::of(staging, library)?;
    // The debug symbols belong to the library they were made with; keeping
    // them is what lets a generation be debugged after newer builds have
    // replaced the files Cargo keeps.
    let symbols = artifact.with_extension("pdb");
    if managed(&symbols, false)? {
        fs::copy(&symbols, staging.join(manifest::SYMBOLS))?;
        description.symbols = Some(Part::of(staging, String::from(manifest::SYMBOLS))?);
    } else if description.profile == Profile::Debug {
        return Err(StoreError::Refused("a debug build without its symbols"));
    }
    paths::new_file(&staging.join(manifest::FILE), description.text().as_bytes())?;
    Ok(())
}

/// Remove the staging of a publication that failed.
fn discard(staging: &Path) -> io::Result<()> {
    match fs::remove_dir_all(staging) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_staging_that_fails_half_way_leaves_nothing() -> Result<(), Box<dyn std::error::Error>> {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/builder-unit-half-staged");
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let store = Store::open(&root)?;
        let artifact = root.join("library.dll");
        fs::write(&artifact, "a library without its symbols")?;
        let mut description = Manifest {
            number: 0,
            identity: String::new(),
            engine: String::new(),
            api: String::new(),
            profile: Profile::Debug,
            sources: None,
            library: Part {
                name: String::new(),
                size: 0,
                sum: 0,
            },
            symbols: None,
        };
        let staged = store.stage(&artifact, &mut description);
        assert!(matches!(staged, Err(StoreError::Refused(_))));
        assert_eq!(fs::read_dir(root.join("generations"))?.count(), 0);
        Ok(())
    }
}
