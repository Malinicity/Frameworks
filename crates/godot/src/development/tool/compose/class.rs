//! A node made one of another class where it stands, as `Change Type` of the Scene dock does:
//! the properties it stores that differ from what its class starts with, its saved connections,
//! its groups and its children go to the new node. What the new one does not take is said.

use super::super::super::dict::{number, text as entry};
use super::super::{place, refs};
use super::act::{create, placeable, text};
use super::{Scene, Stop, refuse};
use godot::classes::{ClassDb, Node, Resource, Script};
use godot::global::var_to_str;
use godot::prelude::*;

/// The flag of a connection that is saved with its scene.
const PERSIST: i64 = 2;

/// A saved connection that starts or ends at the node.
struct Wire {
    source: Gd<Node>,
    signal: StringName,
    callable: Callable,
    target: Gd<Node>,
    flags: i64,
}

fn wires(root: &Gd<Node>, node: &Gd<Node>) -> Vec<Wire> {
    let mut found = Vec::new();
    for source in refs::tree(root) {
        for signal in source.get_signal_list().iter_shared() {
            let signal = StringName::from(entry(&signal, "name").as_str());
            for held in source.get_signal_connection_list(&signal).iter_shared() {
                let flags = number(&held, "flags");
                let callable = held
                    .get("callable")
                    .and_then(|value| value.try_to::<Callable>().ok());
                let Some(callable) = callable.filter(|_| flags & PERSIST != 0) else {
                    continue;
                };
                let target = callable
                    .object()
                    .and_then(|object| object.try_cast::<Node>().ok());
                if let Some(target) = target
                    && (source == *node || target == *node)
                {
                    found.push(Wire {
                        source: source.clone(),
                        signal: signal.clone(),
                        callable,
                        target,
                        flags,
                    });
                }
            }
        }
    }
    found
}

/// The same call, with what it binds or leaves out, on another node.
fn aimed(callable: &Callable, target: &Gd<Node>) -> Option<Callable> {
    let method = callable.method_name()?;
    let held = Callable::from_object_method(target, &method);
    let was = callable.to_variant();
    let left = was.call("get_unbound_arguments_count", &[]);
    let left = usize::try_from(left.try_to::<i64>().ok()?).ok()?;
    if left > 0 {
        return Some(held.unbind(left));
    }
    let bound = was.call("get_bound_arguments", &[]);
    let bound = bound.try_to::<VarArray>().ok()?;
    Some(if bound.is_empty() {
        held
    } else {
        held.bindv(&bound)
    })
}

/// A value as a row says it: a resource by its file or its class.
fn said(value: &Variant) -> String {
    if value.is_nil() {
        return String::new();
    }
    match value.try_to::<Gd<Resource>>() {
        Ok(held) if held.get_path().is_empty() => held.get_class().to_string(),
        Ok(held) => held.get_path().to_string(),
        Err(_) => var_to_str(value).to_string(),
    }
}

/// Whether a node of `class` may hold the script.
fn holds(class: &str, script: &Variant) -> bool {
    script.try_to::<Gd<Script>>().is_ok_and(|script| {
        let base = script.get_instance_base_type();
        ClassDb::singleton().is_parent_class(&StringName::from(class), &base)
    })
}

/// Give `new` what `old` stores otherwise than a node of its class starts with.
fn copy(scene: &mut Scene, at: &str, old: &Gd<Node>, new: &mut Gd<Node>) -> Result<(), Stop> {
    let mut fresh = create(&old.get_class().to_string())?;
    let script = old.get("script");
    if !script.is_nil() {
        fresh.set("script", &script);
        if holds(&new.get_class().to_string(), &script) {
            new.set("script", &script);
        } else {
            scene.row(at, "script", said(&script), String::new());
        }
    }
    let changed: Vec<(String, Variant)> = refs::stored(&old.clone().upcast())
        .into_iter()
        .filter(|name| name != "script")
        .map(|name| {
            let value = old.get(name.as_str());
            (name, value)
        })
        .filter(|(name, value)| fresh.get(name.as_str()) != *value)
        .collect();
    fresh.free();
    for (name, value) in changed {
        new.set(name.as_str(), &value);
        let now = new.get(name.as_str());
        if now != value {
            scene.row(at, &name, said(&value), said(&now));
        }
    }
    Ok(())
}

/// Reconnect what was connected, leaving out what the new node has no signal or method for.
fn rewire(
    scene: &mut Scene,
    at: &str,
    wires: Vec<Wire>,
    (old, new): (&Gd<Node>, &Gd<Node>),
) -> Result<(), Stop> {
    for wire in wires {
        let method = wire.callable.method_name().ok_or_else(|| {
            Stop::Failed(String::from("tool: a saved connection names no method"))
        })?;
        let name = wire.signal.to_string();
        let mut source = wire.source.clone();
        let mut callable = Some(wire.callable.clone());
        let mut lost = false;
        if wire.source == *old {
            source = new.clone();
            lost = !new.has_signal(&wire.signal);
        }
        let mut target = wire.target.clone();
        if wire.target == *old {
            target = new.clone();
            lost |= old.has_method(&method) && !new.has_method(&method);
            callable = aimed(&wire.callable, new);
        }
        let Some(callable) = callable.filter(|_| !lost) else {
            let to = place(&scene.root, &target);
            let held = [&name, " -> ", &to, ".", &method.to_string()].concat();
            scene.row(at, "connection", held, String::new());
            continue;
        };
        let signal = wire.signal.to_variant();
        let made = source.call(
            "connect",
            &[
                signal.clone(),
                callable.to_variant(),
                wire.flags.to_variant(),
            ],
        );
        if made.try_to::<i64>().ok() != Some(0) {
            let why = ["tool: the connection of ", &name, " cannot be made again"];
            return Err(Stop::Failed(why.concat()));
        }
    }
    Ok(())
}

/// `["change_class", node, class]`. Gives back the node that was replaced.
pub(super) fn change(
    scene: &mut Scene,
    edit: &VarArray,
    references: &mut [refs::Reference],
) -> Result<Vec<Gd<Node>>, Stop> {
    let (at, class) = (text(edit, 1)?, text(edit, 2)?);
    let old = placeable(scene, &at)?;
    if scene.inherited.contains(&old.instance_id().to_i64()) {
        return Err(refuse("inherited", "node", &at));
    }
    if old != scene.root && !old.get_scene_file_path().is_empty() {
        return Err(refuse("instanced", "node", &at));
    }
    let before = old.get_class().to_string();
    if before == class {
        return Ok(Vec::new());
    }
    scene.row(&at, "class", before, class.clone());
    replace(scene, &at, old, &class, references)
}

/// Put a new node of `class` where `old` stands, with what it stores, its saved connections, its
/// groups and its children. Gives back the node that was replaced.
pub(super) fn replace(
    scene: &mut Scene,
    at: &str,
    mut old: Gd<Node>,
    class: &str,
    references: &mut [refs::Reference],
) -> Result<Vec<Gd<Node>>, Stop> {
    let root = old == scene.root;
    let mut new = create(class)?;
    new.set_name(&old.get_name());
    copy(scene, at, &old, &mut new)?;
    let wires = wires(&scene.root, &old);
    for wire in &wires {
        let mut source = wire.source.clone();
        source.call(
            "disconnect",
            &[wire.signal.to_variant(), wire.callable.to_variant()],
        );
    }
    old.replace_by_ex(&new).keep_groups(true).done();
    if root {
        scene.root = new.clone();
    }
    rewire(scene, at, wires, (&old, &new))?;
    for (node, _) in &mut scene.reset {
        if *node == old {
            *node = new.clone();
        }
    }
    if let Some(broken) = refs::retarget(references, &scene.root, (&old, &new)) {
        old.free();
        return Err(super::referenced(broken));
    }
    Ok(vec![old])
}
