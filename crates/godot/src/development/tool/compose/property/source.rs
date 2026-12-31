//! Where a node gets what its scene does not write: the scene it instances or inherits, or
//! else its class. And what the scene, saved now, would write of each node.

use super::super::super::super::dict::text as word;
use super::super::{Scene, Stop, act};
use godot::classes::{ClassDb, Node, Object, PackedScene, ResourceLoader};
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
        let inherits = |held: &Gd<Node>| scene.inherited.contains(&held.instance_id().to_i64());
        let loaded = |held: &Gd<Node>| {
            let own = held.get_scene_file_path().to_string();
            let found = (!own.is_empty()).then(|| ResourceLoader::singleton().load(own.as_str()));
            found
                .flatten()
                .and_then(|found| found.try_cast::<PackedScene>().ok())
        };
        // A node inside an instance starts as the outermost instance this scene writes makes
        // it, or as the base does where that instance is inherited. The path in it is kept.
        // Only the root of what a scene inherits is set; its file is the scene itself, which
        // still names the base on disk after this request cleared the inheritance.
        let (part, inner) = match act::instance_holding(scene, node) {
            Some(top) if inherits(&top) => {
                (act::base(&scene.path), Some(scene.root.get_path_to(node)))
            }
            Some(top) => (loaded(&top), Some(top.get_path_to(node))),
            None if *node == scene.root => {
                (act::base(&scene.path).filter(|_| inherits(node)), None)
            }
            None => (loaded(node), None),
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
        let found = match &inner {
            Some(path) => made.get_node_or_null(path),
            None => Some(made.clone()),
        };
        let Some(node) = found else {
            made.free();
            return Err(unmade());
        };
        Ok(Self {
            node,
            made,
            from: part.get_path().to_string(),
        })
    }

    /// What `name` holds untouched, as `holder` would hold it: a node is the one at the same
    /// place from `holder`. Or else what is said instead.
    pub(super) fn value(&self, holder: &Gd<Node>, name: &str) -> Result<Variant, &'static str> {
        const ELSEWHERE: &str = "a node of the scene it comes from";
        let made = self.node.clone().upcast::<Object>();
        let holding = holder.clone().upcast::<Object>();
        let value = start(&made, &holding, name).ok_or(NONE)?;
        if let Ok(Some(target)) = value.try_to::<Option<Gd<Node>>>() {
            let path = self.node.get_path_to(&target);
            let found = holder.get_node_or_null(&path);
            return found.map(|held| held.to_variant()).ok_or(ELSEWHERE);
        }
        (!holds_node(&value)).then_some(value).ok_or(ELSEWHERE)
    }

    pub(super) fn free(self) {
        self.made.free();
    }
}

/// Said of a property that what it comes from does not start with.
pub(super) const NONE: &str = "none";

/// What `name` holds in `made`, as the Inspector finds what a property of `holder` reverts to.
/// An element of a list `holder` filled is one `made` has not, and asking it is an engine
/// error: it reverts only when `holder` itself says to what.
pub(super) fn start(made: &Gd<Object>, holder: &Gd<Object>, name: &str) -> Option<Variant> {
    let listed = || {
        let held = made.get_property_list();
        held.iter_shared().any(|item| word(&item, "name") == name)
    };
    if !element(name) || listed() {
        return Some(made.get(name));
    }
    holder
        .property_can_revert(name)
        .then(|| holder.property_get_revert(name))
}

/// Whether `name` is a field of one element of a list, as the engine names them:
/// `bind/0/pose`, `bones/0/name`, `surface_0/material`.
fn element(name: &str) -> bool {
    let mut parts = name.split('/');
    parts.next_back();
    parts.any(|part| {
        let number = part.rsplit_once('_').map_or(part, |(_, held)| held);
        !number.is_empty() && number.bytes().all(|held| held.is_ascii_digit())
    })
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
pub(in super::super) fn written_by(
    root: &Gd<Node>,
) -> Result<BTreeMap<String, BTreeSet<String>>, Stop> {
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
