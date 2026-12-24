//! The data-only sidecar `<name>.fwext` beside `<name>.gdextension`: who the extension is, what
//! it works with, and notes on classes and members the engine reports. It declares no code and no
//! path, grants nothing and changes no call. What cannot be taken whole is refused with the file
//! and the line.

mod apply;
mod read;
#[cfg(test)]
mod tests;

use crate::paths;
use crate::project_files;
use crate::run::Failure;
use crate::store::StoreError;
use compiler::Fnv;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use visual::catalog::Catalog;

const EXTENSION: &str = "fwext";
const DESCRIPTOR: &str = "gdextension";
/// The most one manifest may weigh.
const LARGEST: u64 = 1 << 18;
/// What comes before the version in the name an engine gives itself.
const PRODUCT: &str = "Godot Engine v";

/// Up to three numbers; those left out are zero.
#[derive(Clone, Debug)]
struct Version {
    numbers: [u32; 3],
    /// How many were written.
    written: usize,
    text: String,
}

impl Version {
    fn of(text: &str) -> Option<Self> {
        let mut numbers = [0_u32; 3];
        let mut places = numbers.iter_mut();
        let mut written = 0;
        for part in text.split('.') {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            *places.next()? = part.parse().ok()?;
            written += 1;
        }
        Some(Self {
            numbers,
            written,
            text: text.to_owned(),
        })
    }

    /// Whether `engine` is not past this one, counting only the numbers written here.
    fn covers(&self, engine: &Self) -> bool {
        let written = self.numbers.iter().take(self.written);
        engine.numbers.iter().take(self.written).le(written)
    }
}

/// A line of a manifest, for what is said when it is refused.
#[derive(Clone, Debug)]
struct Place {
    file: String,
    line: usize,
}

impl Place {
    fn refuse(&self, why: &[&str]) -> StoreError {
        let line = self.line.to_string();
        StoreError::Manifest([&why.concat(), ": ", &self.file, ":", &line].concat())
    }
}

#[derive(Debug)]
struct Dependency {
    identity: String,
    minimum: Option<Version>,
    place: Place,
}

/// What both a class and a member can be told.
#[derive(Debug, Default)]
struct Told {
    label: Option<String>,
    category: Option<String>,
    help: Option<String>,
}

#[derive(Debug)]
struct ClassNote {
    name: String,
    told: Told,
    place: Place,
}

#[derive(Debug)]
struct MemberNote {
    class: String,
    name: String,
    told: Told,
    signature: Option<String>,
    /// Declared to change nothing. It is only said: calls are still taken as writing.
    read_only: bool,
    /// The pin and what it admits, as text.
    pins: Vec<(String, String)>,
    place: Place,
}

#[derive(Debug)]
struct Manifest {
    identity: String,
    provenance: String,
    version: Version,
    minimum: Version,
    maximum: Option<Version>,
    dependencies: Vec<Dependency>,
    classes: Vec<ClassNote>,
    members: Vec<MemberNote>,
    /// Where `[extension]` is.
    place: Place,
}

/// Every manifest of a project, and a digest of their names and bytes.
#[derive(Debug)]
pub(super) struct Manifests {
    held: Vec<Manifest>,
    digest: u64,
}

/// The manifest at `path` of the project in `root`: its name inside it and its text.
fn source(root: &Path, path: &Path) -> Result<(String, String), StoreError> {
    let inside = path.strip_prefix(root).map_or(path, |held| held);
    let name = inside.to_string_lossy().replace('\\', "/");
    let refuse = |why: &str| StoreError::Manifest([why, ": ", &name].concat());
    paths::ordinary(path, false).map_err(|_| refuse("a manifest is not a plain file"))?;
    if !path.with_extension(DESCRIPTOR).is_file() {
        return Err(refuse(
            "the extension of a manifest is missing: no .gdextension of its name is beside it",
        ));
    }
    let mut held = String::new();
    let file = fs::File::open(path)?;
    file.take(LARGEST + 1)
        .read_to_string(&mut held)
        .map_err(|_| refuse("a manifest is not text"))?;
    if held.len() as u64 > LARGEST {
        return Err(refuse("a manifest is larger than allowed"));
    }
    Ok((name, held))
}

/// Each identity once, and each dependency there in a version that serves.
fn related(held: &[Manifest]) -> Result<(), StoreError> {
    let mut seen = BTreeSet::new();
    for manifest in held {
        if !seen.insert(manifest.identity.as_str()) {
            let why = ["two manifests declare the extension ", &manifest.identity];
            return Err(manifest.place.refuse(&why));
        }
    }
    for needed in held.iter().flat_map(|manifest| &manifest.dependencies) {
        let found = held.iter().find(|held| held.identity == needed.identity);
        let Some(found) = found else {
            let why = ["missing dependency ", &needed.identity];
            return Err(needed.place.refuse(&why));
        };
        let low = needed.minimum.as_ref();
        if let Some(low) = low.filter(|low| found.version.numbers < low.numbers) {
            let why = [
                "incompatible version of ",
                &needed.identity,
                ": ",
                &low.text,
                " or later is needed and it is ",
                &found.version.text,
            ];
            return Err(needed.place.refuse(&why));
        }
    }
    Ok(())
}

/// The manifests of the project in `root`, each beside its extension and all agreeing.
pub(super) fn gather(root: &Path, cancel: &AtomicBool) -> Result<Manifests, StoreError> {
    let mut held = Vec::new();
    let mut whole = Fnv::new();
    for path in project_files(root, &[EXTENSION], cancel)? {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled.into());
        }
        let (name, text) = source(root, &path)?;
        whole.blob(name.as_bytes());
        whole.blob(text.as_bytes());
        held.push(read::manifest(&name, text)?);
    }
    related(&held)?;
    Ok(Manifests {
        held,
        digest: whole.finish(),
    })
}

impl Manifests {
    pub fn digest(&self) -> u64 {
        self.digest
    }

    /// The files read, as named inside the project.
    pub fn names(&self) -> Vec<&str> {
        let names = self
            .held
            .iter()
            .map(|manifest| manifest.place.file.as_str());
        names.collect()
    }

    /// Refuse an `engine`, as a catalog names what made it, that a manifest does not work with.
    pub fn admit(&self, engine: &str) -> Result<(), StoreError> {
        let spelled = engine.strip_prefix(PRODUCT).and_then(|rest| {
            let end = rest.find(|next: char| !next.is_ascii_digit() && next != '.');
            let numbers = end.map_or(Some(rest), |end| rest.get(..end))?;
            Version::of(numbers.trim_end_matches('.'))
        });
        for manifest in &self.held {
            let Some(version) = &spelled else {
                let why = ["the version of the engine is not known: ", engine];
                return Err(manifest.place.refuse(&why));
            };
            let early = version.numbers < manifest.minimum.numbers;
            let maximum = manifest.maximum.as_ref();
            let late = maximum.is_some_and(|maximum| !maximum.covers(version));
            if early || late {
                let maximum = maximum.map_or("any", |held| held.text.as_str());
                let why = [
                    "incompatible version of the engine: ",
                    &manifest.identity,
                    " works with ",
                    &manifest.minimum.text,
                    " to ",
                    maximum,
                    " and it is ",
                    &version.text,
                ];
                return Err(manifest.place.refuse(&why));
            }
        }
        Ok(())
    }

    /// `catalog`, the classes a project adds, with what the manifests say of them.
    pub fn annotate(&self, catalog: Catalog) -> Result<Catalog, StoreError> {
        apply::annotate(&self.held, catalog)
    }
}
