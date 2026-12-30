//! What in a scene points at one of its nodes: a path, a node held as a value, or a connection.
//! What pointed somewhere before an edit must point there after it.

use super::super::dict::{number, text};
use super::place;
use godot::classes::{ClassDb, Node, Object, PackedScene, Resource, Script};
use godot::prelude::*;
use godot::register::info::PropertyUsageFlags;
use std::collections::BTreeSet;

/// The flag of a connection that is saved with its scene.
const PERSIST: i64 = 2;
/// The properties of a node that say where the paths of its resources start.
const BASES: [&str; 2] = ["root_node", "root_path"];

pub(super) struct Reference {
    holder: Gd<Node>,
    property: String,
    /// The path as written and the property that says where it starts; nothing for a node held
    /// as a value.
    path: Option<(NodePath, Option<&'static str>)>,
    target: Gd<Node>,
}

/// A reference that would no longer say what it said.
pub(super) struct Broken {
    pub(super) by: String,
    pub(super) property: String,
    pub(super) path: String,
}

/// Every node under `root`, `root` first.
pub(super) fn tree(root: &Gd<Node>) -> Vec<Gd<Node>> {
    let mut found = vec![root.clone()];
    let mut at = 0;
    while let Some(node) = found.get(at) {
        let children = node.get_children();
        found.extend(children.iter_shared());
        at += 1;
    }
    found
}

pub(super) fn stored(object: &Gd<Object>) -> Vec<String> {
    let stored = PropertyUsageFlags::STORAGE.ord() as i64;
    object
        .get_property_list()
        .iter_shared()
        .filter(|item| number(item, "usage") & stored != 0)
        .map(|item| text(&item, "name"))
        .collect()
}

fn start(holder: &Gd<Node>, via: Option<&str>) -> Option<Gd<Node>> {
    let Some(via) = via else {
        return Some(holder.clone());
    };
    let path = holder.get(via).try_to::<NodePath>().ok()?;
    resolve(holder, &path)
}

/// The node `path` names from `from`. One from the root of a running tree is not followed.
fn resolve(from: &Gd<Node>, path: &NodePath) -> Option<Gd<Node>> {
    if path.is_absolute() || path.get_name_count() == 0 {
        return None;
    }
    from.get_node_or_null(path)
}

struct Walk<'a> {
    root: &'a Gd<Node>,
    holder: Gd<Node>,
    seen: BTreeSet<i64>,
    found: Vec<Reference>,
}

impl Walk<'_> {
    fn inside(&self, node: &Gd<Node>) -> bool {
        node == self.root || self.root.is_ancestor_of(node)
    }

    fn value(&mut self, value: &Variant, property: &str, in_resource: bool) {
        match value.get_type() {
            VariantType::NODE_PATH => {
                let Ok(path) = value.try_to::<NodePath>() else {
                    return;
                };
                // A resource is read from where its node says, and else from the node.
                let based = BASES.into_iter().filter(|_| in_resource).map(Some);
                let found = based.chain([None]).find_map(|via| {
                    let from = start(&self.holder, via)?;
                    let target = resolve(&from, &path)?;
                    Some((via, target))
                });
                if let Some((via, target)) = found {
                    self.found.push(Reference {
                        holder: self.holder.clone(),
                        property: property.to_owned(),
                        path: Some((path, via)),
                        target,
                    });
                }
            }
            VariantType::OBJECT => {
                if let Ok(node) = value.try_to::<Gd<Node>>() {
                    if self.inside(&node) {
                        self.found.push(Reference {
                            holder: self.holder.clone(),
                            property: property.to_owned(),
                            path: None,
                            target: node,
                        });
                    }
                } else if let Ok(resource) = value.try_to::<Gd<Resource>>() {
                    self.resource(resource, property);
                }
            }
            VariantType::ARRAY => {
                if let Ok(list) = value.try_to::<VarArray>() {
                    for item in list.iter_shared() {
                        self.value(&item, property, in_resource);
                    }
                } else {
                    // A list of one type is read item by item.
                    let size = value.call("size", &[]).try_to::<i64>();
                    for index in 0..size.into_iter().sum() {
                        let item = value.call("get", &[index.to_variant()]);
                        self.value(&item, property, in_resource);
                    }
                }
            }
            VariantType::DICTIONARY => {
                let keys = value.call("keys", &[]);
                let values = value.call("values", &[]);
                self.value(&keys, property, in_resource);
                self.value(&values, property, in_resource);
            }
            _ => {}
        }
    }

    fn resource(&mut self, resource: Gd<Resource>, property: &str) {
        let skipped = resource.clone().try_cast::<PackedScene>().is_ok()
            || resource.clone().try_cast::<Script>().is_ok();
        if skipped || !self.seen.insert(resource.instance_id().to_i64()) {
            return;
        }
        let object = resource.upcast::<Object>();
        for name in stored(&object) {
            let value = object.get(name.as_str());
            self.value(&value, property, true);
        }
    }
}

/// Every reference from a node of the scene to a node of the scene.
pub(super) fn gather(root: &Gd<Node>) -> Vec<Reference> {
    let mut walk = Walk {
        root,
        holder: root.clone(),
        seen: BTreeSet::new(),
        found: Vec::new(),
    };
    for node in tree(root) {
        walk.holder = node.clone();
        walk.seen.clear();
        let class = StringName::from(&node.get_class());
        let object = node.clone().upcast::<Object>();
        for name in stored(&object) {
            let value = object.get(name.as_str());
            // What a class has of its own is not something the author wrote.
            let own = ClassDb::singleton()
                .class_get_property_default_value(&class, &StringName::from(name.as_str()));
            if value.get_type() == VariantType::NODE_PATH && value == own {
                continue;
            }
            walk.value(&value, &name, false);
        }
    }
    walk.found
}

/// What a value that is still to be written to `holder` reaches as the scene stands.
pub(super) fn reached(
    root: &Gd<Node>,
    holder: &Gd<Node>,
    property: &str,
    value: &Variant,
) -> Vec<Reference> {
    let mut walk = Walk {
        root,
        holder: holder.clone(),
        seen: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.value(value, property, false);
    walk.found
}

/// Point what pointed at or from `old` at `new`, which took its place. A property that holds
/// the node as a value is given the new one; one that does not take it is said.
pub(super) fn retarget(
    references: &mut [Reference],
    root: &Gd<Node>,
    (old, new): (&Gd<Node>, &Gd<Node>),
) -> Option<Broken> {
    for held in references {
        if held.holder == *old {
            held.holder = new.clone();
        }
        if held.target != *old {
            continue;
        }
        held.target = new.clone();
        if held.path.is_some() {
            continue;
        }
        let value = held.holder.get(held.property.as_str());
        if value.try_to::<Gd<Node>>().is_ok_and(|held| held == *old) {
            held.holder.set(held.property.as_str(), &new.to_variant());
        }
        // Where the old node was not held whole, or the new one is not taken.
        let now = held.holder.get(held.property.as_str());
        if now.try_to::<Gd<Node>>().map_or(true, |held| held == *old) {
            return Some(Broken {
                by: place(root, &held.holder),
                property: held.property.clone(),
                path: String::new(),
            });
        }
    }
    None
}

/// The first of `references` that does not reach what it reached, among those whose node is
/// still in the scene.
pub(super) fn broken(root: &Gd<Node>, references: &[Reference]) -> Option<Broken> {
    let inside = |node: &Gd<Node>| node == root || root.is_ancestor_of(node);
    references
        .iter()
        .filter(|held| inside(&held.holder))
        .find(|held| {
            let now = match &held.path {
                Some((path, via)) => {
                    start(&held.holder, *via).and_then(|from| resolve(&from, path))
                }
                None => Some(held.target.clone()).filter(|target| inside(target)),
            };
            now.is_none_or(|now| now != held.target)
        })
        .map(|held| Broken {
            by: place(root, &held.holder),
            property: held.property.clone(),
            path: held
                .path
                .as_ref()
                .map_or_else(String::new, |(path, _)| path.to_string()),
        })
}

/// The ends of the first saved connection that crosses the edge of what is under `node`: what
/// emits, then what hears.
pub(super) fn crossing(root: &Gd<Node>, node: &Gd<Node>) -> Option<(String, String)> {
    let under = |held: &Gd<Node>| held == node || node.is_ancestor_of(held);
    for source in tree(root) {
        for signal in source.get_signal_list().iter_shared() {
            let name = text(&signal, "name");
            let list = source.get_signal_connection_list(name.as_str());
            for held in list.iter_shared() {
                if number(&held, "flags") & PERSIST == 0 {
                    continue;
                }
                let target = held
                    .get("callable")
                    .and_then(|value| value.try_to::<Callable>().ok())
                    .and_then(|callable| callable.object())
                    .and_then(|object| object.try_cast::<Node>().ok());
                if let Some(target) = target
                    && under(&source) != under(&target)
                {
                    return Some((place(root, &source), place(root, &target)));
                }
            }
        }
    }
    None
}
