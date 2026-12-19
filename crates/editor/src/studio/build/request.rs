//! What was asked of a compile or a build, held unchanged from the moment it
//! is asked until what it produced is run.

use super::project::{Closed, Folder};
use super::script_sources::Sources;
use crate::studio::run::project::Game;
use crate::studio::workspace::{Document, Workspace};
use builder::Profile;
use std::path::PathBuf;
use std::sync::Arc;
use visual::authoring::SessionIdentity;

/// One document a request was made from.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Held {
    key: u64,
    id: u128,
    session: SessionIdentity,
    meaning: u64,
}

impl Held {
    fn of(document: &Document) -> Self {
        let (session, meaning) = document.authoring().build_identity();
        Self {
            key: document.key(),
            id: document.id().number(),
            session,
            meaning,
        }
    }
}

/// The document a request starts at and every open one it imports.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Source {
    root: u64,
    documents: Vec<Held>,
    /// The project, when all its documents are built together.
    folder: Option<Folder>,
    /// Its documents that were not open.
    closed: Vec<Closed>,
    /// The scripts the project was asked about.
    scripts: Option<Arc<Sources>>,
}

impl Source {
    pub(in crate::studio) fn root(&self) -> u64 {
        self.root
    }

    pub(in crate::studio) fn keys(&self) -> impl Iterator<Item = u64> {
        self.documents.iter().map(|held| held.key)
    }

    pub(super) const fn folder(&self) -> Option<&Folder> {
        self.folder.as_ref()
    }

    pub(super) fn closed(&self) -> &[Closed] {
        &self.closed
    }

    pub(super) fn scripts(&self) -> Option<&Arc<Sources>> {
        self.scripts.as_ref()
    }

    pub(super) fn read(&mut self, closed: Vec<Closed>, scripts: Option<Arc<Sources>>) {
        self.closed = closed;
        self.scripts = scripts;
    }
}

/// Where a built library goes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Destination {
    BuildOnly,
    /// Into the project of the user, whose scenes use it.
    Install(Game),
    Run(Game),
}

/// What a build needs beyond the source, resolved once when it is asked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    pub(in crate::studio) profile: Profile,
    pub(in crate::studio) engine: PathBuf,
    pub(in crate::studio) destination: Destination,
    /// The preferences as they stood, to tell whether they still do.
    pub(super) chosen: (Option<PathBuf>, Option<PathBuf>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    pub(in crate::studio) token: u64,
    pub(in crate::studio) source: Source,
    /// Absent for Compile, which needs neither an engine nor a folder.
    pub(in crate::studio) settings: Option<Settings>,
    /// Counts changes of profile and preferences; a build asked before one is
    /// not the build that would be asked now.
    pub(super) epoch: u64,
}

impl Request {
    /// Whether it ends when the library is in the project of the user.
    pub(super) fn installs(&self) -> bool {
        let settings = self.settings.as_ref();
        settings.is_some_and(|held| matches!(held.destination, Destination::Install(_)))
    }
}

/// What becomes of a worker's answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Decision {
    Ignore,
    Canceled,
    Superseded,
    Failed,
    Accept,
}

pub(super) fn decide(
    active: Option<u64>,
    done: u64,
    canceled: bool,
    current: bool,
    success: bool,
) -> Decision {
    if active != Some(done) {
        return Decision::Ignore;
    }
    if canceled {
        return Decision::Canceled;
    }
    if !current {
        return Decision::Superseded;
    }
    if !success {
        return Decision::Failed;
    }
    Decision::Accept
}

impl Workspace {
    /// The document in front with what it imports, or with every open one of
    /// the project in `folder` when it is part of it, as they are now. `None`
    /// when two open documents answer to the identity of one import.
    pub(in crate::studio) fn source(&self, folder: Option<&Folder>) -> Option<Source> {
        let root = self.document()?.key();
        let admits = |document: &Document| {
            let path = document.path().zip(folder);
            path.is_some_and(|(path, folder)| folder.admits(path))
        };
        if admits(self.document()?) {
            let open = self.documents().iter().filter(|document| admits(document));
            return Some(Source {
                root,
                documents: open.map(Held::of).collect(),
                folder: folder.cloned(),
                closed: Vec::new(),
                scripts: None,
            });
        }
        let mut documents: Vec<Held> = Vec::new();
        let mut pending = vec![root];
        while let Some(key) = pending.pop() {
            if documents.iter().any(|held| held.key == key) {
                continue;
            }
            let document = self.get(key)?;
            documents.push(Held::of(document));
            for import in &document.authoring().symbols().imports {
                let mut open = self
                    .documents()
                    .iter()
                    .filter(|other| other.id() == import.document);
                let found = open.next();
                if open.next().is_some() {
                    return None;
                }
                pending.extend(found.map(|document| document.key()));
            }
        }
        documents.sort_by_key(|held| held.key);
        Some(Source {
            root,
            documents,
            folder: None,
            closed: Vec::new(),
            scripts: None,
        })
    }

    /// Whether `source` is still what [`Workspace::source`] would give.
    /// Allocates nothing: the interface asks every frame.
    pub(in crate::studio) fn matches(&self, source: &Source) -> bool {
        let Some(front) = self.document() else {
            return false;
        };
        let part = match &source.folder {
            Some(folder) => front.path().is_some_and(|path| folder.holds(path)),
            None => front.key() == source.root,
        };
        part && self.unchanged(source)
    }

    /// [`Workspace::matches`] whichever document is in front.
    pub(in crate::studio) fn unchanged(&self, source: &Source) -> bool {
        // A document of the project opened since is as it was read until it
        // is edited.
        let edited = |folder: &Folder| {
            self.documents().iter().any(|document| {
                document.is_dirty()
                    && document.path().is_some_and(|path| folder.holds(path))
                    && !source.keys().any(|key| key == document.key())
            })
        };
        if source.folder.as_ref().is_some_and(edited) {
            return false;
        }
        source.documents.iter().all(|held| {
            let Some(document) = self.get(held.key) else {
                return false;
            };
            let (session, meaning) = document.authoring().build_identity();
            document.id().number() == held.id
                && session == held.session
                && meaning == held.meaning
                && (source.folder.is_some()
                    || document.authoring().symbols().imports.iter().all(|import| {
                        let open = self
                            .documents()
                            .iter()
                            .filter(|other| other.id() == import.document)
                            .count();
                        let taken = source
                            .documents
                            .iter()
                            .any(|held| held.id == import.document.number());
                        open == usize::from(taken)
                    }))
        })
    }
}

#[cfg(test)]
mod tests;
