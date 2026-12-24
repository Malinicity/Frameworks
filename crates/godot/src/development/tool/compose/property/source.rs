//! Where a node gets what its scene does not write: the scene it instances or inherits, or
//! else its class. And what the scene, saved now, would write of each node.

use super::super::{Scene, Stop, act};
use godot::classes::{ClassDb, Node, PackedScene, ResourceLoader};
use godot::global::Error;
use godot::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// A node made only to be read, which holds what the one of the scene would hold untouched.
pub(super) struct Source {
    made: Gd<Node>,
    node: Gd<Node>,
    /// The scene it was made of; empty when it is of the class alone.
    pub(super) from: String,
}

impl Source {
    /// The one of the node at `at`. A scene is taken as the engine holds it loaded, so that
    /// what it shares with its instances is shared here too.
    pub(super) fn of(scene: &Scene, node: &Gd<Node>, at: &str) -> Result<Self, Stop> {
        let unmade = || Stop::Failed(["tool: what ", at, " comes from cannot be made"].concat());
        // Only the root of what a scene inherits is set; its file is the scene itself.
        let part = if *node == scene.root {
            act::base(&scene.path)
        } else {
            let own = node.get_scene_file_path().to_string();
            let held = (!own.is_empty()).then(|| ResourceLoader::singleton().load(own.as_str()));
            held.flatten()
                .and_then(|held| held.try_cast::<PackedScene>().ok())
        };
        let Some(part) = part else {
            let class = StringName::from(&node.get_class());
            let made = ClassDb::singleton().instantiate(&class);
            let made = made.try_to::<Gd<Node>>().map_err(|_| unmade())?;
            return Ok(Self {
                node: made.clone(),
                made,
                from: String::new(),
            });
        };
        let made = part.instantiate().ok_or_else(unmade)?;
        Ok(Self {
            node: made.clone(),
            made,
            from: part.get_path().to_string(),
        })
    }

    /// What `name` holds untouched, as `holder` would hold it: a node is the one at the same
    /// place from `holder`. Nothing when there is no saying it.
    pub(super) fn value(&self, holder: &Gd<Node>, name: &str) -> Option<Variant> {
        let value = self.node.get(name);
        if let Ok(Some(target)) = value.try_to::<Option<Gd<Node>>>() {
            let path = self.node.get_path_to(&target);
            return holder.get_node_or_null(&path).map(|held| held.to_variant());
        }
        (!holds_node(&value)).then_some(value)
    }

    pub(super) fn free(self) {
        self.made.free();
    }
}

fn holds_node(value: &Variant) -> bool {
    let inside = |list: &Variant| {
        let size = list.call("size", &[]).try_to::<i64>();
        (0..size.into_iter().sum())
            .any(|index: i64| holds_node(&list.call("get", &[index.to_variant()])))
    };
    match value.get_type() {
        VariantType::OBJECT => value.try_to::<Gd<Node>>().is_ok(),
        VariantType::ARRAY => inside(value),
        VariantType::DICTIONARY => {
            inside(&value.call("keys", &[])) || inside(&value.call("values", &[]))
        }
        _ => false,
    }
}

/// The names of the properties the scene under `root` writes of each node, by place.
pub(super) fn written_by(root: &Gd<Node>) -> Result<BTreeMap<String, BTreeSet<String>>, Stop> {
    let unpacked = || Stop::Failed(String::from("tool: the scene cannot be packed"));
    let mut packed = PackedScene::new_gd();
    if packed.pack(root) != Error::OK {
        return Err(unpacked());
    }
    let state = packed.get_state().ok_or_else(unpacked)?;
    let mut found = BTreeMap::new();
    for index in 0..state.get_node_count() {
        let path = state.get_node_path(index).to_string();
        let at = path.strip_prefix("./").map_or(path.as_str(), |held| held);
        let names = (0..state.get_node_property_count(index))
            .map(|held| state.get_node_property_name(index, held).to_string())
            .collect();
        found.insert(at.to_owned(), names);
    }
    Ok(found)
}
