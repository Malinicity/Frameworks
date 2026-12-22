//! What a project adds to the engine: the classes of its extensions, read by
//! the engine when the author asks for it.

use crate::studio::Studio;
use crate::studio::build::project::Folder;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use visual::catalog::Catalog;
use visual::semantic::Symbols;

/// How much is known of the project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::studio) enum Reading {
    /// There is none, or it was only opened and nothing of it was read.
    Alone,
    Never,
    /// As it was the last time it was asked.
    Kept,
    Fresh {
        /// The scripts the engine could not load.
        broken: Vec<String>,
    },
    Failed {
        why: String,
        /// Whether what was kept of the project is offered all the same.
        kept: bool,
    },
}

impl Reading {
    pub(super) const fn told(&self) -> &'static str {
        match self {
            Self::Alone => "Engine members",
            Self::Never => "Engine members · sync to read the classes of the project",
            Self::Kept => "Engine members · project classes as they were last read",
            Self::Fresh { .. } => "Engine members and classes of the project",
            Self::Failed { .. } => "Engine members · the project classes could not be read",
        }
    }

    /// Whether the catalog holds the classes of the project's extensions.
    pub(super) const fn holds_classes(&self) -> bool {
        matches!(
            self,
            Self::Kept | Self::Fresh { .. } | Self::Failed { kept: true, .. }
        )
    }

    /// What went wrong, for the author to see.
    pub(in crate::studio) fn trouble(&self) -> Option<String> {
        match self {
            Self::Failed { why, .. } => Some(why.clone()),
            Self::Fresh { broken } if !broken.is_empty() => {
                Some(["Godot cannot load: ", &broken.join(", ")].concat())
            }
            _ => None,
        }
    }
}

/// The classes of documents: the engine has them too once they are built.
#[derive(Default)]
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

/// The names of the classes of every document of the project: the open ones as they are, the
/// others as they are kept.
fn all(folder: &Folder, ours: &mut Ours, cancel: &AtomicBool) -> Result<(), String> {
    let closed = folder.closed(&ours.open, cancel)?;
    let closed = closed.iter();
    ours.names
        .extend(closed.flat_map(|(_, held)| classes(&held.symbols)));
    Ok(())
}

fn known(
    (root, program): (&Path, Option<&Path>),
    (folder, names): (&Folder, &[String]),
    engine: Catalog,
    cancel: &AtomicBool,
) -> (Catalog, Reading) {
    match builder::stored_classes(root, (folder.path(), names), program, cancel) {
        Some(own) => (engine.joined(&own), Reading::Kept),
        None => (engine, Reading::Never),
    }
}

/// `engine` with what was known of the project.
pub(super) fn kept(
    at: (&Path, Option<&Path>),
    project: Option<(&Folder, Ours)>,
    engine: Catalog,
    cancel: &AtomicBool,
) -> (Catalog, Reading) {
    let Some((folder, mut ours)) = project else {
        return (engine, Reading::Alone);
    };
    // A document that cannot be read only leaves its names unfiltered; a build reports it.
    if all(folder, &mut ours, cancel).is_err() && cancel.load(Ordering::Acquire) {
        return (engine, Reading::Never);
    }
    known(at, (folder, &ours.names), engine, cancel)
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
    let found = all(folder, &mut ours, cancel).and_then(|()| {
        let place = (folder.path(), &*ours.names);
        let found = builder::refresh_classes(root, program, place, &engine, cancel);
        found.map_err(|error| error.to_string())
    });
    match found {
        Ok(found) => {
            let broken = found.broken;
            (engine.joined(&found.catalog), Reading::Fresh { broken })
        }
        Err(why) => {
            let at = (root, program);
            let (catalog, before) = known(at, (folder, &ours.names), engine, cancel);
            let kept = before == Reading::Kept;
            (catalog, Reading::Failed { why, kept })
        }
    }
}
