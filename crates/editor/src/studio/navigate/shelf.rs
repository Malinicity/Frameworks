//! The documents of the project that are not open, read to look through them.
//! They are data: nothing of them runs, and none of them is changed here.

use super::{Nav, Wish};
use crate::storage::{self, Base, Disk};
use crate::studio::build::project::{Folder, same_file};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::document::{DocumentData, DocumentId};

pub struct Shut {
    pub path: PathBuf,
    pub name: String,
    pub base: Base,
    pub data: DocumentData,
    pub authoring: Authoring,
}

/// What was read of the project, and what could not be.
#[derive(Clone, Default)]
pub struct Shelf {
    pub held: Arc<Vec<Shut>>,
    pub unread: Arc<Vec<String>>,
}

impl std::fmt::Debug for Shelf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shelf")
            .field("held", &self.held.len())
            .field("unread", &self.unread)
            .finish()
    }
}

fn shut(path: &Path) -> Result<Shut, String> {
    let shown = storage::display(path);
    let failed = |why: &str| [&shown, ": ", why].concat();
    let loaded = storage::load(&Disk, path).map_err(|error| failed(error.message()))?;
    let authoring = Authoring::restore(&loaded.document);
    let authoring = authoring.map_err(|error| failed(error.message()))?;
    let name = path.file_stem().map(|name| name.to_string_lossy());
    Ok(Shut {
        path: loaded.path,
        name: name.map_or(shown, |name| name.into_owned()),
        base: loaded.base,
        data: *loaded.document,
        authoring,
    })
}

fn read(folder: &Folder, open: &[PathBuf]) -> Shelf {
    let mut shelf = (Vec::new(), Vec::new());
    let files = match folder.files(&AtomicBool::new(false)) {
        Ok(files) => files,
        Err(why) => {
            shelf.1.push(why);
            Vec::new()
        }
    };
    for path in files {
        if open.iter().any(|held| same_file(held, &path)) {
            continue;
        }
        match shut(&path) {
            Ok(held) => shelf.0.push(held),
            Err(why) => shelf.1.push(why),
        }
    }
    Shelf {
        held: Arc::new(shelf.0),
        unread: Arc::new(shelf.1),
    }
}

impl Studio {
    /// Read what is not open of the project, and then do what was asked.
    pub(super) fn consult(&mut self, wish: Wish) -> Task<Message> {
        self.travel.token = self.travel.token.wrapping_add(1);
        let token = self.travel.token;
        let Some(folder) = self.project_folder() else {
            self.travel.shelf = Shelf::default();
            return self.consulted(wish);
        };
        let open = self.workspace.documents().iter();
        let open: Vec<_> = open.filter_map(|held| held.path()).collect();
        let open: Vec<_> = open.into_iter().map(Path::to_path_buf).collect();
        self.travel.reading = true;
        #[cfg(test)]
        {
            self.navigate(Nav::Read(token, read(&folder, &open), wish))
        }
        #[cfg(not(test))]
        crate::studio::build::spawn(
            move || read(&folder, &open),
            move |answer| {
                let shelf = match answer {
                    Ok(shelf) => shelf,
                    Err(why) => Shelf {
                        unread: Arc::new(Vec::from([String::from(why)])),
                        ..Shelf::default()
                    },
                };
                Message::Nav(Nav::Read(token, shelf, wish))
            },
        )
    }

    /// Every document that can be looked through: those that are open, as
    /// they are, and then the rest of the project as its files say.
    pub(in crate::studio) fn sources(
        &self,
    ) -> impl Iterator<Item = (Option<u64>, &str, &Authoring)> {
        let open = self.workspace.documents().iter();
        let open = open.map(|held| (Some(held.key()), held.name(), held.authoring()));
        // One that was opened since it was read counts once.
        let held = |id: DocumentId| {
            let mut open = self.workspace.documents().iter();
            open.any(|held| held.id() == id)
        };
        let shut = self.travel.shelf.held.iter();
        let shut = shut.filter(move |shut| !held(shut.authoring.id()));
        open.chain(shut.map(|shut| (None, shut.name.as_str(), &shut.authoring)))
    }

    /// Where the document `id` of the project is, when it was read.
    pub(in crate::studio) fn shelved(&self, id: u128) -> Option<&Path> {
        let mut shut = self.travel.shelf.held.iter();
        let held = shut.find(|shut| shut.authoring.id().number() == id)?;
        Some(&held.path)
    }
}
