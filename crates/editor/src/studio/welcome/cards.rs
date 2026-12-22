//! What the row of a recent project says about its folder: a bounded reading of
//! one root at a time, never a walk of its tree.

use crate::storage::manifest;
use std::io::ErrorKind;
use std::path::Path;

/// What the path of a project leads to. Only "not found" is missing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Place {
    #[default]
    Unknown,
    Folder,
    Missing,
    Denied,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Card {
    place: Place,
    name: Option<String>,
    version: Option<String>,
    manifest: Option<String>,
}

impl Card {
    pub const fn place(&self) -> Place {
        self.place
    }

    /// The name the engine settings give the project.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The engine version the engine settings declare.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The name of the project file, when there is exactly one.
    pub fn manifest(&self) -> Option<&str> {
        self.manifest.as_deref()
    }
}

fn place(root: &Path) -> Place {
    match std::fs::metadata(root) {
        Ok(found) if found.is_dir() => Place::Folder,
        Ok(_) => Place::Missing,
        Err(error) => match error.kind() {
            ErrorKind::NotFound => Place::Missing,
            ErrorKind::PermissionDenied => Place::Denied,
            _ => Place::Unknown,
        },
    }
}

/// Look at the folder of one project. What cannot be read stays unknown.
pub fn examine(root: &Path) -> Card {
    let place = place(root);
    if place != Place::Folder {
        return Card {
            place,
            ..Card::default()
        };
    }
    let mut card = Card {
        place,
        ..Card::default()
    };
    // What cannot be read stays unknown.
    if let Ok((name, version)) = builder::summary(root) {
        (card.name, card.version) = (name, version);
    }
    if let Ok(claimed) = manifest::candidates(root)
        && let [one] = claimed.as_slice()
        && one.irregular().is_none()
    {
        let name = one.path().file_name();
        card.manifest = name.map(|name| name.to_string_lossy().into_owned());
    }
    card
}
