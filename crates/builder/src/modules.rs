//! The handwritten Rust of a game: the `rust_modules` folder of its project.
//!
//! Every `name.rs` in it, and every folder `name` with a `mod.rs`, is a module
//! of the game library, compiled where it is, beside what the compiler wrote:
//! one crate, one registration and one world. The folder is its author's. It is
//! only read here; generation and cleanup never write or remove anything in it.

pub mod playtest;
mod scan;
#[cfg(test)]
mod tests;

use crate::paths;
use crate::store::StoreError;
use compiler::{Fnv, Generated};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use visual::catalog::Catalog;

/// The folder of a project that holds its handwritten modules.
pub const MODULES: &str = "rust_modules";
/// The file a module of several files starts at.
const ROOT: &str = "mod.rs";
/// How deep the folders are followed, and how much all the files may weigh.
const DEPTH: usize = 16;
const LARGEST: u64 = 64 << 20;
/// Names Rust does not give a module, not even written as `r#name`.
const RESERVED: [&str; 5] = ["_", "self", "Self", "super", "crate"];

/// One handwritten module of a project: its name and the file it starts at.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RustModule {
    pub name: String,
    pub file: PathBuf,
}

/// The handwritten modules of the project at `project`, by name. A project
/// without the folder has none.
pub fn rust_modules(project: &Path) -> io::Result<Vec<RustModule>> {
    let entries = match fs::read_dir(project.join(MODULES)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let leaf = entry.file_name().to_string_lossy().into_owned();
        if leaf.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            let file = path.join(ROOT);
            if file.is_file() {
                found.push(RustModule { name: leaf, file });
            }
        } else if let Some(name) = leaf.strip_suffix(".rs") {
            found.push(RustModule {
                name: name.to_owned(),
                file: path,
            });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

fn refused(parts: &[&str]) -> StoreError {
    StoreError::Modules(parts.concat())
}

/// A file of the folder, named from it with `/`.
struct Held {
    name: String,
    bytes: Vec<u8>,
}

/// Every file under `folder`, which is named `inside` from the modules folder.
/// Hidden entries are not the game's; a link is refused, never followed.
fn read(
    folder: &Path,
    inside: &str,
    depth: usize,
    weighed: &mut u64,
    found: &mut Vec<Held>,
) -> Result<(), StoreError> {
    if depth > DEPTH || paths::ordinary(folder, true).is_err() {
        return Err(refused(&[
            MODULES,
            "/",
            inside,
            ": not a plain folder, or nested too deep",
        ]));
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let leaf = entry.file_name();
        let Some(leaf) = leaf.to_str() else {
            return Err(refused(&[MODULES, ": a file without a readable name"]));
        };
        if leaf.starts_with('.') {
            continue;
        }
        let name = [inside, leaf].concat();
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            read(&path, &[&name, "/"].concat(), depth + 1, weighed, found)?;
            continue;
        }
        if paths::ordinary(&path, false).is_err() {
            return Err(refused(&[MODULES, "/", &name, ": not a plain file"]));
        }
        let mut bytes = Vec::new();
        let left = LARGEST.saturating_sub(*weighed);
        fs::File::open(&path)?
            .take(left + 1)
            .read_to_end(&mut bytes)?;
        *weighed += bytes.len() as u64;
        if *weighed > LARGEST {
            return Err(refused(&[MODULES, ": more than 64 MiB of files"]));
        }
        found.push(Held { name, bytes });
    }
    Ok(())
}

/// The modules of a project as one build takes them.
pub(crate) struct Handwritten {
    project: PathBuf,
    modules: Vec<RustModule>,
    files: Vec<Held>,
    digest: u64,
}

impl Handwritten {
    /// What the project at `project` adds to its library; nothing when it has
    /// no module.
    pub(crate) fn gather(project: &Path) -> Result<Option<Self>, StoreError> {
        let folder = project.join(MODULES);
        if !paths::present(&folder)? {
            return Ok(None);
        }
        // The crate names these files, and so do the errors of the compiler and
        // the symbols: by the spelling Cargo knows them by.
        let project = paths::presentation(fs::canonicalize(project)?);
        let folder = project.join(MODULES);
        let mut files = Vec::new();
        read(&folder, "", 0, &mut 0, &mut files)?;
        files.sort_by(|a, b| a.name.cmp(&b.name));
        let modules = rust_modules(&project)?;
        admit_names(&modules, &files)?;
        if modules.is_empty() {
            return Ok(None);
        }
        let mut hash = Fnv::new();
        hash.blob(folder.as_os_str().as_encoded_bytes());
        for held in &files {
            hash.blob(held.name.as_bytes());
            hash.blob(&held.bytes);
        }
        Ok(Some(Self {
            project,
            modules,
            files,
            digest: hash.finish(),
        }))
    }

    /// What a build means: what the documents mean and what was written by hand.
    pub(crate) fn joined(&self, semantic: u64) -> u64 {
        let mut hash = Fnv::new();
        hash.number(u128::from(semantic));
        hash.number(u128::from(self.digest));
        hash.finish()
    }

    /// Whether the folder still holds what was gathered.
    pub(crate) fn unchanged(&self) -> Result<bool, StoreError> {
        let now = Self::gather(&self.project)?;
        Ok(now.is_some_and(|held| held.digest == self.digest))
    }

    /// What the compiler wrote, with the `crate::data` the modules read the
    /// documents by.
    pub(crate) fn typed(generated: &Generated) -> Result<Generated, StoreError> {
        let data = generated.data.clone();
        let data = data.map_err(|why| refused(&[MODULES, ": crate::data: ", &why]))?;
        let mut made = generated.clone();
        made.files.push(data);
        Ok(made)
    }

    /// What the root of the generated crate says of them.
    pub(crate) fn declarations(&self) -> Result<String, StoreError> {
        let mut out = String::from(
            "\npub mod data;\n\
             \n// The handwritten modules of the project, compiled where they are.\n\
             #[warn(warnings)]\npub mod modules {\n",
        );
        for module in &self.modules {
            let Some(path) = module.file.to_str() else {
                return Err(refused(&[MODULES, ": a path the compiler cannot be given"]));
            };
            out.extend([
                "    #[path = \"",
                &path.replace('\\', "/"),
                "\"]\n    pub mod r#",
                &module.name,
                ";\n",
            ]);
        }
        out.push_str("}\n");
        // What their playtests are written with: the exported game is no test build.
        out.extend([
            "\n#[cfg(test)]\npub mod playtest {\n",
            include_str!("modules/playtest.rs"),
            "}\n",
        ]);
        Ok(out)
    }

    /// The classes each source registers, as `(file, name, line)`; a source
    /// that registers a library of its own is refused.
    fn classes(&self) -> Result<Vec<(&str, String, usize)>, StoreError> {
        let mut found = Vec::new();
        for held in &self.files {
            if !held.name.ends_with(".rs") {
                continue;
            }
            let Ok(text) = std::str::from_utf8(&held.bytes) else {
                return Err(refused(&[MODULES, "/", &held.name, ": not UTF-8 text"]));
            };
            let scanned = scan::scan(text);
            if let Some(line) = scanned.registers {
                return Err(refused(&[
                    MODULES,
                    "/",
                    &held.name,
                    ":",
                    &line.to_string(),
                    ": the game library is registered by Frameworks; remove this #[gdextension]",
                ]));
            }
            let classes = scanned.classes.into_iter();
            found.extend(classes.map(|class| (held.name.as_str(), class.name, class.line)));
        }
        Ok(found)
    }

    /// Whether any class is written by hand, so that the engine's are asked for.
    pub(crate) fn declares_classes(&self) -> Result<bool, StoreError> {
        Ok(!self.classes()?.is_empty())
    }

    /// Refuse a handwritten class whose name the engine, the documents, a core
    /// or another module already has.
    pub(crate) fn admit(
        &self,
        generated: &Generated,
        engine: Option<&Catalog>,
    ) -> Result<(), StoreError> {
        let mut taken: BTreeMap<String, &str> = BTreeMap::new();
        for owner in engine.into_iter().flat_map(Catalog::owners) {
            taken.insert(String::from(&*owner.name), "a class of the engine");
        }
        for (files, whose) in [
            (&generated.files, "a class of the documents"),
            (&generated.cores, "a class of a core"),
        ] {
            for file in files.iter().filter(|file| file.path.ends_with(".rs")) {
                for class in scan::scan(&file.text).classes {
                    taken.insert(class.name, whose);
                }
            }
        }
        for (file, name, line) in self.classes()? {
            if let Some(whose) = taken.get(&name) {
                return Err(refused(&[
                    MODULES,
                    "/",
                    file,
                    ":",
                    &line.to_string(),
                    ": the class name ",
                    &name,
                    " is already ",
                    whose,
                ]));
            }
            taken.insert(name, "a class of another handwritten source");
        }
        Ok(())
    }
}

/// Every Rust source belongs to a module, and every module has a name of its
/// own that Rust takes.
fn admit_names(modules: &[RustModule], files: &[Held]) -> Result<(), StoreError> {
    let mut names = std::collections::BTreeSet::new();
    for module in modules {
        let name = module.name.as_str();
        if !crate::store::named(name) || RESERVED.contains(&name) {
            return Err(refused(&[
                MODULES,
                "/",
                name,
                ": a module is named with letters, digits and _, and not with a word of Rust paths",
            ]));
        }
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(refused(&[MODULES, ": two modules are named ", name]));
        }
    }
    for held in files {
        if held.name == ROOT {
            return Err(refused(&[
                MODULES,
                "/mod.rs: each file here is a module of its own; there is no root file",
            ]));
        }
        let Some((folder, _)) = held.name.split_once('/') else {
            continue;
        };
        if held.name.ends_with(".rs") && !modules.iter().any(|module| module.name == folder) {
            return Err(refused(&[
                MODULES,
                "/",
                &held.name,
                ": its folder has no mod.rs, so nothing would compile it",
            ]));
        }
    }
    Ok(())
}
