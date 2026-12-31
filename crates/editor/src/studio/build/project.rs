//! The documents of a project: every one in its folder is built with the
//! others, open or not.

use super::{Level, Line};
use crate::storage::{self, Base, Disk};
use crate::studio::Studio;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use visual::authoring::Refactor;
use visual::catalog::Catalog;
use visual::semantic::{Settings, Symbols};

/// Where the editor installs what it builds.
const INSTALLED: &str = "frameworks_generated";
/// A folder with this file is not part of the engine project.
const IGNORED: &str = ".gdignore";
/// How deep the folders of a project are followed, and how much is listed.
const DEPTH: usize = 64;
const ENTRIES: usize = 1 << 20;

const CANCELED: &str = "Canceled";

/// The folder of an engine project, with links and junctions resolved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Folder(PathBuf);

/// A document of the project that is not open, as it was read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Closed {
    pub path: PathBuf,
    pub document: u128,
    base: Base,
}

fn same(first: &Component<'_>, second: &Component<'_>) -> bool {
    let [first, second] = [first, second].map(|part| part.as_os_str().to_string_lossy());
    first == second || first.to_lowercase() == second.to_lowercase()
}

/// Whether two resolved paths name one file, as Windows compares them.
pub(in crate::studio) fn same_file(first: &Path, second: &Path) -> bool {
    let mut others = second.components();
    first
        .components()
        .all(|part| others.next().is_some_and(|other| same(&part, &other)))
        && others.next().is_none()
}

fn skipped(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case(INSTALLED)
}

impl Folder {
    /// How a document of the project is named where it is not open: by its
    /// place in the folder.
    pub(super) fn shown(&self, path: &Path) -> String {
        storage::display(path.strip_prefix(&self.0).map_or(path, |inside| inside))
    }

    pub(crate) fn of(dir: &Path) -> Option<Self> {
        storage::resolve(dir).ok().map(Self)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(in crate::studio) fn is_at(&self, path: &Path) -> bool {
        same_file(&self.0, path)
    }

    /// What is left of `path` inside the folder, when it is inside.
    fn inside<'p>(&self, path: &'p Path) -> Option<&'p Path> {
        let mut rest = path.components();
        for part in self.0.components() {
            if !same(&part, &rest.next()?) {
                return None;
            }
        }
        Some(rest.as_path())
    }

    /// Whether `path` is somewhere inside. Touches no file.
    pub(in crate::studio) fn holds(&self, path: &Path) -> bool {
        self.inside(path).is_some()
    }

    /// Whether the document at `path` is part of the project.
    pub(in crate::studio) fn admits(&self, path: &Path) -> bool {
        let Some(inside) = self.inside(path) else {
            return false;
        };
        let mut at = self.0.clone();
        let folders = inside.parent().into_iter().flat_map(Path::components);
        for part in folders {
            at.push(part);
            if skipped(&part.as_os_str().to_string_lossy()) || at.join(IGNORED).exists() {
                return false;
            }
        }
        !self.0.join(IGNORED).exists()
    }

    /// Every document file of the project, in a stable order. Links are not
    /// followed: what they lead to inside the project is found where it is.
    pub(crate) fn files(&self, cancel: &AtomicBool) -> Result<Vec<PathBuf>, String> {
        let mut files = Vec::new();
        let mut folders = Vec::from([(self.0.clone(), 0)]);
        let mut listed = 0;
        while let Some((folder, depth)) = folders.pop() {
            if cancel.load(Ordering::Acquire) {
                return Err(String::from(CANCELED));
            }
            if folder.join(IGNORED).exists() {
                continue;
            }
            let failed = |error: std::io::Error| {
                [&storage::display(&folder), ": ", &error.to_string()].concat()
            };
            for entry in std::fs::read_dir(&folder).map_err(failed)? {
                let entry = entry.map_err(failed)?;
                listed += 1;
                if listed > ENTRIES || depth > DEPTH {
                    return Err(String::from(
                        "The project folder is too large to look through",
                    ));
                }
                let kind = entry.file_type().map_err(failed)?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let path = entry.path();
                if kind.is_dir() && !skipped(&name) {
                    folders.push((path, depth + 1));
                } else if kind.is_file()
                    && path
                        .extension()
                        .is_some_and(|held| held.eq_ignore_ascii_case(storage::EXTENSION))
                {
                    files.push(path);
                }
            }
        }
        files.sort_unstable();
        Ok(files)
    }

    /// The documents of the project that are not at one of `open`, read.
    pub(in crate::studio) fn closed(
        &self,
        open: &[PathBuf],
        cancel: &AtomicBool,
    ) -> Result<Vec<(Closed, visual::document::DocumentData)>, String> {
        let mut closed = Vec::new();
        for path in self.files(cancel)? {
            if open.iter().any(|held| same_file(held, &path)) {
                continue;
            }
            if cancel.load(Ordering::Acquire) {
                return Err(String::from(CANCELED));
            }
            let loaded = storage::load(&Disk, &path).map_err(|error| {
                let line = error.line().map(|line| line.to_string());
                let line = line.map(|line| [":", &line].concat());
                let shown = storage::display(&path);
                let parts = [
                    shown.as_str(),
                    line.as_deref().map_or("", |line| line),
                    ": ",
                ];
                let mut text = [parts.concat(), error.said()].concat();
                if let Some(about) = refused(&path, error.line()) {
                    text.extend([" (", &about, ")"]);
                }
                text
            })?;
            let held = Closed {
                path: loaded.path,
                document: loaded.document.id.number(),
                base: loaded.base,
            };
            closed.push((held, *loaded.document));
        }
        Ok(closed)
    }

    /// Whether the files of the project are still those a build read.
    pub(super) fn unchanged(
        &self,
        open: &[PathBuf],
        closed: &[Closed],
        cancel: &AtomicBool,
    ) -> Result<bool, String> {
        let now = self.closed(open, cancel)?;
        Ok(now.iter().map(|(held, _)| held).eq(closed))
    }
}

/// What in the document at `path` is wrong, when it was refused as a whole.
fn refused(path: &Path, line: Option<usize>) -> Option<String> {
    let whole = line.is_none().then(|| fs::read_to_string(path).ok())?;
    visual::document::explain(&whole?)
}

impl Studio {
    /// The root of the project in use. A remembered one is not in use until it
    /// is selected.
    pub(in crate::studio) fn project_path(&self) -> Option<&Path> {
        let chosen = self.prefs.project.as_deref();
        chosen.filter(|_| self.project_active)
    }

    pub(in crate::studio) fn project_folder(&self) -> Option<Folder> {
        Folder::of(self.project_path()?)
    }

    /// What the project is called: the name of its folder.
    pub(in crate::studio) fn project_name(&self) -> String {
        let path = self.project_path();
        let name = path.and_then(Path::file_name);
        name.map_or_else(
            || String::from("No project"),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// Give a document that enters the project with its first file a class
    /// for its functions, named like the file: two documents of a project
    /// cannot share one.
    pub(in crate::studio) fn name_library(&mut self, key: u64, path: &Path) {
        let folder = self.project_folder();
        if !folder.is_some_and(|folder| folder.admits(path)) {
            return;
        }
        let Some(document) = self.workspace.get(key) else {
            return;
        };
        let symbols = document.authoring().symbols();
        if document.binding().is_some() || symbols.settings.library.is_some() {
            return;
        }
        let engine = self.reference.held().map(|held| &held.catalog);
        let Some(name) = library_name(path, symbols, engine) else {
            return;
        };
        let settings = Settings {
            library: Some(name),
            ..symbols.settings.clone()
        };
        let planned = document.plan(&Refactor::Configure(settings));
        let named = planned.and_then(|plan| self.workspace.commit(key, plan));
        if let Err(error) = named {
            self.build.lines.push(Line {
                level: Level::Warning,
                text: [
                    "The functions of the document have no class of their own: ",
                    error.message(),
                ]
                .concat(),
                target: None,
            });
        }
    }
}

/// The class for the functions of the document kept at `file`: named like the
/// file, with `Library` after it where `engine` or a class of the document has
/// that name; none when both are taken.
pub(in crate::studio) fn library_name(
    file: &Path,
    symbols: &Symbols,
    engine: Option<&Catalog>,
) -> Option<Box<str>> {
    let plain = class_name(&file.file_stem()?.to_string_lossy());
    let longer = [&plain, "Library"].concat();
    let free = |name: &String| {
        let native = engine.is_some_and(|held| held.owner(name).is_some());
        let mut classes = symbols.classes.iter();
        !native && !classes.any(|class| class.name.eq_ignore_ascii_case(name))
    };
    [plain, longer].into_iter().find(free).map(Into::into)
}

/// A class named like the words of `text`.
pub(crate) fn class_name(text: &str) -> String {
    let mut name = String::new();
    for word in text.split(|held: char| !held.is_ascii_alphanumeric()) {
        let mut letters = word.chars();
        name.extend(letters.next().map(|first| first.to_ascii_uppercase()));
        name.extend(letters);
    }
    if !name.starts_with(|first: char| first.is_ascii_alphabetic()) {
        name.insert_str(0, "Document");
    }
    name.truncate(LONGEST);
    name
}

/// Letters of a name made from a file, with room for what is added to it.
pub(in crate::studio) const LONGEST: usize = 48;

#[cfg(test)]
mod tests;
