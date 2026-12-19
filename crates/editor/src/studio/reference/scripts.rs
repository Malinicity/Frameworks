//! What a project adds to the engine: the classes of its scripts and of its
//! extensions, read by the engine when the author asks for it.

use crate::studio::Studio;
use crate::studio::build::project::Folder;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use visual::catalog::Catalog;
use visual::semantic::Symbols;

/// How much is known of the project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::studio) enum Reading {
    /// There is none.
    Alone,
    Never,
    /// As it was the last time it was asked.
    Kept,
    Fresh {
        /// The scripts the engine could not load.
        broken: Vec<String>,
    },
    Failed(String),
}

impl Reading {
    pub(super) const fn told(&self) -> &'static str {
        match self {
            Self::Alone => "Engine members",
            Self::Never => "Engine members · sync to read the scripts of the project",
            Self::Kept => "Engine members · scripts as they were last read",
            Self::Fresh { .. } => "Engine members and scripts of the project",
            Self::Failed(_) => "Engine members · the scripts could not be read",
        }
    }

    /// What went wrong, for the author to see.
    pub(in crate::studio) fn trouble(&self) -> Option<String> {
        match self {
            Self::Failed(why) => Some(why.clone()),
            Self::Fresh { broken } if !broken.is_empty() => {
                Some(["Godot cannot load: ", &broken.join(", ")].concat())
            }
            _ => None,
        }
    }
}

/// The classes of documents: the engine has them too once they are built.
pub(super) struct Ours {
    names: Vec<String>,
    open: Vec<PathBuf>,
}

fn classes(symbols: &Symbols) -> impl Iterator<Item = String> + '_ {
    symbols.classes.iter().map(|held| String::from(&*held.name))
}

impl Studio {
    pub(super) fn ours(&self) -> Ours {
        let documents = self.workspace.documents();
        let names = documents
            .iter()
            .flat_map(|held| classes(held.authoring().symbols()));
        let open = documents.iter().filter_map(|held| held.binding());
        Ours {
            names: names.collect(),
            open: open.map(|held| held.path.clone()).collect(),
        }
    }
}

/// `engine` with what was known of the project.
pub(super) fn kept(root: &Path, project: Option<&Folder>, engine: Catalog) -> (Catalog, Reading) {
    let Some(folder) = project else {
        return (engine, Reading::Alone);
    };
    match builder::stored_scripts(root, folder.path()) {
        Some(own) => (engine.joined(&own), Reading::Kept),
        None => (engine, Reading::Never),
    }
}

/// `engine` with what the project says now, or with what was known of it and
/// why it could not be asked.
pub(super) fn read(
    root: &Path,
    program: Option<&Path>,
    (folder, mut ours): (&Folder, Ours),
    engine: Catalog,
    cancel: &AtomicBool,
) -> (Catalog, Reading) {
    let closed = folder.closed(&ours.open, cancel);
    let found = closed.and_then(|closed| {
        let closed = closed.iter();
        ours.names
            .extend(closed.flat_map(|(_, held)| classes(&held.symbols)));
        let place = (folder.path(), &*ours.names);
        let found = builder::refresh_scripts(root, program, place, &engine, cancel);
        found.map_err(|error| error.to_string())
    });
    match found {
        Ok(found) => {
            let broken = found.broken;
            (engine.joined(&found.catalog), Reading::Fresh { broken })
        }
        Err(why) => (kept(root, Some(folder), engine).0, Reading::Failed(why)),
    }
}

/// `engine` with what the project in `folder` says its scripts declare now, or
/// why it could not be asked. Nothing known from before stands in for it.
pub(in crate::studio) fn exact_project(
    root: &Path,
    program: &Path,
    (folder, ours): (&Folder, &[String]),
    cancel: &AtomicBool,
) -> Result<Catalog, String> {
    let known = builder::stored(root, Some(program), cancel).filter(|held| held.current);
    let known = match known {
        Some(held) => held.catalog,
        None => builder::refresh(root, Some(program), cancel).map_err(|error| error.to_string())?,
    };
    let place = (folder.path(), ours);
    let found = builder::refresh_scripts(root, Some(program), place, &known, cancel);
    let found = found.map_err(|error| error.to_string())?;
    Ok(known.joined(&found.catalog))
}
