//! A scene made to stop inheriting another, as `Clear Inheritance` of the Scene dock: the nodes
//! it inherits become its own. The engine keeps what a scene inherits on its root and gives a
//! library no way to take it off, so a node of the same class takes the root's place.

use super::super::{place, refs};
use super::local::{Carried, adopt_connections, under};
use super::property::written_by;
use super::{Refused, Scene, Stop, act, class};
use godot::classes::Node;
use godot::prelude::*;

/// `["clear_inheritance"]`. Gives back the root that was replaced.
pub(super) fn clear(
    scene: &mut Scene,
    references: &mut [refs::Reference],
) -> Result<Vec<Gd<Node>>, Stop> {
    let root = scene.root.clone();
    let inherits = scene.inherited.contains(&root.instance_id().to_i64());
    let Some(base) = act::base(&scene.path).filter(|_| inherits) else {
        return Err(Stop::Refused(Refused {
            code: "not_inherited",
            fields: Vec::new(),
        }));
    };
    scene.row(".", "inherits", base.get_path().to_string(), String::new());
    // From here on no node is inherited, and what was reset to an inherited value is written.
    let inherited = std::mem::take(&mut scene.inherited);
    scene.reset.retain(|(node, _)| {
        node.is_instance_valid() && !inherited.contains(&node.instance_id().to_i64())
    });
    let class = root.get_class().to_string();
    let replaced = class::replace(scene, ".", root, &class, references)?;
    adopt_connections(&scene.root)?;
    keep(scene)?;
    Ok(replaced)
}

/// What is inside an imported file can only be named by the engine's cache, so the scene keeps
/// its own copy of what it now writes; every file of the project stays a reference.
fn keep(scene: &Scene) -> Result<(), Stop> {
    let written = written_by(&scene.root)?;
    let mut carried = Carried::keeping_files(&scene.path);
    let mut all = Vec::new();
    under(&scene.root, &mut all);
    for node in all {
        if let Some(names) = written.get(&place(&scene.root, &node)) {
            carried.named(&node.to_variant(), names.iter().cloned())?;
        }
    }
    Ok(())
}
