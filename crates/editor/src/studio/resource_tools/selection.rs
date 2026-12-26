//! What the author chose, kept by what it is and not by the row it is drawn in: a scene by its
//! unique id or its path, a node by its place and class. A reading that no longer has exactly one
//! of each drops the choice.

use super::{Form, Stage};
use crate::studio::assets::Found;
use builder::{Asset, Chosen, SceneNode};

const GONE: &str = "What was chosen is gone, or is no longer the only one there is. Choose again";

/// The scene that was chosen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Picked {
    uid: String,
    path: String,
}

fn is(node: &SceneNode, chosen: &Chosen) -> bool {
    let class = node.held.as_ref().map(|held| held.class.as_str());
    node.path == chosen.node && class == Some(chosen.class.as_str())
}

impl Form {
    fn found(&self) -> Option<&Found> {
        self.found
            .as_ref()?
            .as_ref()
            .ok()
            .map(std::convert::AsRef::as_ref)
    }

    /// The chosen nodes as the tool is told of them, in the order they were chosen.
    pub(super) fn chosen(&self) -> Vec<Chosen> {
        self.nodes.clone()
    }

    pub fn scene_path(&self) -> Option<&str> {
        self.scene.as_ref().map(|held| held.path.as_str())
    }

    pub fn is_picked(&self, asset: &Asset) -> bool {
        self.scene_path() == Some(asset.path.as_str())
    }

    /// Where `node` of the chosen scene comes among the chosen ones.
    pub fn order(&self, node: &SceneNode) -> Option<usize> {
        self.nodes.iter().position(|held| is(node, held))
    }

    pub(super) fn pick_scene(&mut self, row: usize) {
        let asset = self.found().and_then(|found| found.assets.get(row));
        let Some(asset) = asset else {
            return;
        };
        let picked = (!self.is_picked(asset)).then(|| Picked {
            uid: asset.uid.clone(),
            path: asset.path.clone(),
        });
        self.scene = picked;
        self.nodes.clear();
        self.changed();
    }

    pub(super) fn pick_node(&mut self, row: usize) {
        let asset = self
            .found()
            .and_then(|found| found.assets.iter().find(|asset| self.is_picked(asset)));
        let node = asset.and_then(|asset| asset.nodes.get(row));
        let Some(chosen) = node.and_then(|node| {
            let class = node.held.as_ref()?.class.clone();
            Some(Chosen {
                node: node.path.clone(),
                class,
            })
        }) else {
            return;
        };
        match self.nodes.iter().position(|held| *held == chosen) {
            Some(at) => drop(self.nodes.remove(at)),
            None => self.nodes.push(chosen),
        }
        self.changed();
    }

    /// Choose the scene and node the dialog was opened on, once they were read, and say whether
    /// it did. When they are not there the author chooses.
    pub(super) fn choose_asked(&mut self) -> bool {
        let Some(run) = self.run.as_ref().filter(|run| run.unread) else {
            return false;
        };
        let asked = run.on.clone();
        // A project that could not be read says why where the scenes are offered. Nothing is
        // known to be gone, and a later reading still looks for what was asked.
        if self.found().is_none() {
            self.offer_choice();
            return false;
        }
        if let Some(run) = &mut self.run {
            run.unread = false;
        }
        let rows = asked.and_then(|(scene, node)| {
            let assets = &self.found()?.assets;
            let at = assets.iter().position(|asset| asset.path == scene)?;
            let nodes = &assets.get(at)?.nodes;
            let row = nodes
                .iter()
                .position(|held| held.path == node && held.held.is_some())?;
            Some((at, row))
        });
        let Some((scene, node)) = rows else {
            self.offer_choice();
            self.note = Some(GONE.to_owned());
            return false;
        };
        self.pick_scene(scene);
        self.pick_node(node);
        true
    }

    fn offer_choice(&mut self) {
        if let Some(run) = &mut self.run {
            run.picking = true;
        }
    }

    /// Find the choice again in a new reading of the project.
    pub(super) fn follow(&mut self) {
        let (Some(picked), Some(found)) = (&self.scene, self.found()) else {
            return;
        };
        let mut same = found.assets.iter().filter(|asset| {
            if picked.uid.is_empty() {
                asset.path == picked.path
            } else {
                asset.uid == picked.uid
            }
        });
        let only = same.next().filter(|_| same.next().is_none());
        let kept = only.filter(|asset| {
            let one = |chosen| asset.nodes.iter().filter(|node| is(node, chosen)).count() == 1;
            self.nodes.iter().all(one)
        });
        match kept.map(|asset| asset.path.clone()) {
            Some(path) => {
                if let Some(picked) = &mut self.scene
                    && picked.path != path
                {
                    picked.path = path;
                    self.changed();
                }
            }
            None => {
                self.scene = None;
                self.nodes.clear();
                self.changed();
                self.offer_choice();
                self.stage = Stage::Idle;
                self.note = Some(GONE.to_owned());
            }
        }
    }
}
