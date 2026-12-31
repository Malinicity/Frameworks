//! The scenes of a project as the panel composes them, read off the thread of the interface.

use crate::studio::assets;
use builder::{Asset, Origin};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Listing {
    /// The scenes of text.
    pub scenes: Vec<Asset>,
    /// The imported models: a node takes one as a child, and none is composed.
    pub models: Vec<Asset>,
    /// Every file a property may be given, as path and class.
    pub resources: Vec<(String, String)>,
    /// Files that could not be read, with the reason.
    pub broken: Vec<(String, String)>,
}

impl Listing {
    pub fn scene(&self, path: &str) -> Option<&Asset> {
        self.scenes.iter().find(|held| held.path == path)
    }

    /// How the node at `path` of the scene at `base` is written: by that scene, or by the one
    /// it inherits the node from.
    pub fn origin_in(&self, base: &str, path: &str) -> Origin {
        let mut base = base;
        // A scene does not inherit itself, so there are no more steps than scenes.
        for _ in &self.scenes {
            let nodes = self.scene(base).into_iter().flat_map(|held| &held.nodes);
            match { nodes }.find(|node| node.path == path) {
                Some(node) => match &node.origin {
                    Origin::Inherited(next) => base = next,
                    origin => return origin.clone(),
                },
                None => break,
            }
        }
        Origin::Here
    }

    /// What can be instanced under a node: every scene and every model.
    pub fn instanced(&self) -> impl Iterator<Item = &Asset> {
        self.scenes.iter().chain(&self.models)
    }

    /// The class of the root of the scene or model at `path`.
    pub fn class_of(&self, path: &str) -> String {
        let found = self.instanced().find(|held| held.path == path);
        let root = found.and_then(|held| held.nodes.first());
        let held = root.and_then(|root| root.held.as_ref());
        held.map_or_else(|| String::from("PackedScene"), |held| held.class.clone())
    }
}

/// Read every scene of text and every model of the project in `root`.
pub fn read(root: &Path) -> Result<Listing, String> {
    let found = assets::read(root, None)?;
    let resources = found.assets.iter();
    let resources = resources.map(|held| (held.path.clone(), held.class.clone()));
    // Only a scene of text and an imported model have nodes.
    let rooted = found.assets.iter().filter(|held| !held.nodes.is_empty());
    let (scenes, models) = rooted
        .cloned()
        .partition(|held| held.path.ends_with(".tscn"));
    Ok(Listing {
        scenes,
        models,
        resources: resources.collect(),
        broken: found.broken.clone(),
    })
}
