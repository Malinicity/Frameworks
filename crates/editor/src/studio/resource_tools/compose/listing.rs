//! The scenes of a project as the panel composes them, read off the thread of the interface.

use crate::studio::assets;
use builder::Asset;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Listing {
    /// The scenes of text.
    pub scenes: Vec<Asset>,
    /// Every file a property may be given, as path and class.
    pub resources: Vec<(String, String)>,
    /// Files that could not be read, with the reason.
    pub broken: Vec<(String, String)>,
}

impl Listing {
    pub fn scene(&self, path: &str) -> Option<&Asset> {
        self.scenes.iter().find(|held| held.path == path)
    }

    /// The class of the root of the scene at `path`.
    pub fn class_of(&self, path: &str) -> String {
        let root = self.scene(path).and_then(|held| held.nodes.first());
        let held = root.and_then(|root| root.held.as_ref());
        held.map_or_else(|| String::from("PackedScene"), |held| held.class.clone())
    }
}

/// Read every scene of text of the project in `root`.
pub fn read(root: &Path) -> Result<Listing, String> {
    let found = assets::read(root, None)?;
    let resources = found.assets.iter();
    let resources = resources.map(|held| (held.path.clone(), held.class.clone()));
    let scenes = found.assets.iter();
    let scenes = scenes.filter(|held| !held.nodes.is_empty() && held.path.ends_with(".tscn"));
    Ok(Listing {
        scenes: scenes.cloned().collect(),
        resources: resources.collect(),
        broken: found.broken.clone(),
    })
}
