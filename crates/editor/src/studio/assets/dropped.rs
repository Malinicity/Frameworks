//! A file of the project dropped on the window, from Godot's folder or any
//! other (canon UX-C08): the graph in front refers to it. Nothing in the
//! project is changed.

use super::{Found, Msg, NOT_OF_GRAPHS, OUTSIDE, read};
use crate::studio::assets::NO_PROJECT;
use crate::studio::build::spawn;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Component, Path};
use std::sync::Arc;

/// What the engine calls `file`, when it is inside the project at `root`.
pub(in crate::studio) fn resource_path(root: &Path, file: &Path) -> Option<String> {
    let root = crate::storage::resolve(root).ok()?;
    let file = crate::storage::resolve(file).ok()?;
    let mut named = String::from("res:/");
    for part in file.strip_prefix(root).ok()?.components() {
        let Component::Normal(part) = part else {
            return None;
        };
        named.push('/');
        named.push_str(part.to_str()?);
    }
    Some(named)
}

impl Studio {
    pub(super) fn locate(&mut self, file: &Path) -> Task<Message> {
        // A dialog in front is what the person is busy with.
        if self.files.dialog.is_some() {
            return Task::none();
        }
        // A document of Frameworks is opened, as File > Open Document does.
        if file
            .extension()
            .is_some_and(|held| held.eq_ignore_ascii_case("fwdoc"))
        {
            return self.open_path(file);
        }
        let Some(folder) = self.project_folder() else {
            self.status = NO_PROJECT;
            return Task::none();
        };
        let root = folder.path().to_path_buf();
        let Some(named) = resource_path(&root, file) else {
            self.status = OUTSIDE;
            return Task::none();
        };
        spawn(
            move || read(&root, None),
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                Message::Assets(Msg::Located(named, found))
            },
        )
    }

    pub(super) fn refer_to(&mut self, path: &str, found: Result<Arc<Found>, String>) {
        let asset = found.ok().and_then(|found| {
            let mut assets = found.assets.iter();
            assets.find(|asset| asset.path == path).cloned()
        });
        match asset {
            Some(asset) => self.place_asset(&asset, None),
            None => self.status = NOT_OF_GRAPHS,
        }
    }
}
