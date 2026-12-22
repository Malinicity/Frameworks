//! The project of the window that a build would install into or run, and what
//! the worker settles about it before anything goes there.

use super::request::{Destination, Source};
use crate::studio::build::project::Folder;
use crate::studio::run::project::Game;
use crate::studio::welcome::entry;
use std::path::{Path, PathBuf};

const OUTSIDE: &str = "Select a document from this project";

pub(super) struct Destined {
    root: PathBuf,
    /// The documents of the request are not those of the project.
    outside: bool,
}

impl Destined {
    /// Nothing for a build that stays in a folder of the editor's own.
    pub(super) fn of(destination: &Destination, source: &Source) -> Option<Self> {
        let (Destination::Install(Game::Own(own)) | Destination::Run(Game::Own(own))) = destination
        else {
            return None;
        };
        let root = own.dir().to_path_buf();
        let there = Folder::of(&root);
        let outside = source
            .folder()
            .is_none_or(|held| there.as_ref() != Some(held));
        Some(Self { root, outside })
    }

    pub(super) fn admit(&self) -> Result<(), String> {
        if self.outside {
            return Err(String::from(OUTSIDE));
        }
        project_file(&self.root)
    }
}

/// Whether `root` still holds exactly one ordinary project file that reads.
/// It touches the disk: a worker asks, never the window.
pub(super) fn project_file(root: &Path) -> Result<(), String> {
    entry::sole(root).map(drop)
}
