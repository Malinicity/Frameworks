//! The properties of a node: what a scene may give them and what it may take back. A value is
//! held to the type the node declares, and read back once set.

mod calls;
mod copy;
mod given;
mod keyed;
mod kinds;
mod library;
mod lists;
mod merge;
mod nested;
mod outside;
mod source;
mod texts;
mod unique;

pub(super) use self::copy::paste;
pub(super) use self::keyed::key;
use self::kinds::{Kind, converted, creatable, declared, fitting, fresh, kind};
use self::library::{drop_theme_item, new_library, new_theme_item, write};
use self::nested::{WITHIN, own};
pub(super) use self::source::written_by;
use self::source::{NONE, Source, start};
pub(super) use self::unique::make as make_unique;
use super::super::super::dict::number;
use super::super::buses;
use super::act::{placeable, text};
use super::{Scene, Stop, refuse_property};
use godot::classes::{Node, Object, Resource, Shader};
use godot::global::var_to_str;
use godot::prelude::*;

/// The longest text shown for a value.
const SHOWN: usize = 1000;

/// What the holder declares of `name`: the node, or a resource the scene holds.
fn named(holder: &Gd<Object>, at: &str, name: &str, said: &str) -> Result<VarDictionary, Stop> {
    let found = declared(holder).into_iter().find(|(held, _)| held == name);
    let node = holder.clone().try_cast::<Node>().ok();
    found
        .map(|(_, item)| item)
        .or_else(|| new_theme_item(holder, name))
        .or_else(|| node.and_then(|node| new_library(&node, name)))
        .ok_or_else(|| refuse_property("no_property", at, said))
}

fn object(value: &Variant) -> Option<Gd<Object>> {
    value.try_to::<Option<Gd<Object>>>().ok().flatten()
}

/// Whether the value is no value, or an empty reference.
fn empty(value: &Variant) -> bool {
    value.is_nil() || (value.get_type() == VariantType::OBJECT && object(value).is_none())
}

fn close(one: f64, other: f64) -> bool {
    (one - other).abs() <= 1e-6 * one.abs().max(1.0)
}

/// Whether the node holds what it was given. A single real number may be kept with less
/// precision than it was written with.
fn same(held: &Variant, wanted: &Variant) -> bool {
    if empty(held) || empty(wanted) {
        return empty(held) && empty(wanted);
    }
    let reals = (held.try_to::<f64>(), wanted.try_to::<f64>());
    if held.get_type() == VariantType::FLOAT
        && let (Ok(held), Ok(wanted)) = reals
    {
        return close(held, wanted);
    }
    // The engine declares some properties as one kind of text and keeps the other.
    let text = |value: &Variant| {
        matches!(
            value.get_type(),
            VariantType::STRING | VariantType::STRING_NAME
        )
    };
    if text(held) && text(wanted) {
        return held.stringify() == wanted.stringify();
    }
    held.get_type() == wanted.get_type() && held == wanted
}

/// The items of a list, when it holds objects.
fn objects(value: &Variant) -> Option<Vec<Variant>> {
    if value.get_type() != VariantType::ARRAY {
        return None;
    }
    let size = value.call("size", &[]).try_to::<i64>();
    let items =
        (0..size.into_iter().sum::<i64>()).map(|index| value.call("get", &[index.to_variant()]));
    let items: Vec<Variant> = items.collect();
    let objects = items
        .iter()
        .any(|item| item.get_type() == VariantType::OBJECT);
    objects.then_some(items)
}

/// A value in words: a node by its place under `root`, a resource by its file.
fn shown(root: &Gd<Node>, value: &Variant) -> String {
    let said = if let Some(items) = objects(value) {
        let items: Vec<String> = items.iter().map(|item| shown(root, item)).collect();
        ["[", &items.join(", "), "]"].concat()
    } else if value.get_type() == VariantType::OBJECT {
        match object(value).map(Gd::try_cast::<Node>) {
            None => String::from("null"),
            Some(Ok(node)) => {
                let place = if node == *root {
                    String::from(".")
                } else {
                    root.get_path_to(&node).to_string()
                };
                ["node ", &place].concat()
            }
            Some(Err(object)) => {
                let path = object
                    .clone()
                    .try_cast::<Resource>()
                    .map(|held| held.get_path().to_string());
                match path {
                    Ok(path) if path.starts_with("res://") && !path.contains("::") => path,
                    _ => ["a ", &object.get_class().to_string(), " of this scene"].concat(),
                }
            }
        }
    } else {
        var_to_str(value).to_string()
    };
    match said.char_indices().nth(SHOWN) {
        Some((end, _)) => [said.get(..end).map_or("", |held| held), "…"].concat(),
        None => said,
    }
}

/// Give the holder the value and say the row, when it keeps it.
fn give(
    scene: &mut Scene,
    holder: &Gd<Object>,
    (at, name, said): (&str, &str, &str),
    value: &Variant,
) -> bool {
    let mut holder = holder.clone();
    let before = shown(&scene.root, &holder.get(name));
    match holder.clone().try_cast::<Node>() {
        Ok(mut node) => write(&mut node, name, value),
        Err(_) => holder.set(name, value),
    }
    let held = holder.get(name);
    if !same(&held, value) {
        return false;
    }
    let after = shown(&scene.root, &held);
    scene.row(at, said, before, after);
    true
}

/// `["set", node, property, [kind, held]]`.
pub(super) fn set(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, path) = (text(edit, 1)?, text(edit, 2)?);
    let node = placeable(scene, &at)?;
    let (holder, name) = nested::holder(scene, &node, &at, &path)?;
    let kind = kind(&named(&holder, &at, &name, &path)?);
    let value = edit.get(3).and_then(|held| held.try_to::<VarArray>().ok());
    let value = value.ok_or_else(|| String::from("tool: an edit is not well formed"))?;
    let bad = || refuse_property("bad_value", &at, &path);
    if text(&value, 0)? == "bus" && !buses::holds(&name) {
        return Err(bad());
    }
    let within = path.contains(WITHIN);
    let holding = (!within).then_some(&node);
    let mut wanted = converted(scene, holding, &kind, &value)?.ok_or_else(bad)?;
    if let Kind::Resources(_) = kind {
        wanted = lists::typed(&holder.get(name.as_str()), &wanted).ok_or_else(bad)?;
    }
    if text(&value, 0)? == "new" {
        started(&wanted, &node, &path);
    }
    scene
        .reset
        .retain(|(held, property)| *held != node || *property != path);
    if give(scene, &holder, (&at, &name, &path), &wanted) {
        Ok(())
    } else {
        Err(bad())
    }
}

/// A new shader starts with the line of its kind, as the engine's own dialog writes it: one
/// with no code has no parameters to list, and the engine reports that as an error.
fn started(value: &Variant, node: &Gd<Node>, path: &str) {
    let Ok(mut shader) = value.try_to::<Gd<Shader>>() else {
        return;
    };
    if !shader.get_code().is_empty() {
        return;
    }
    let kind = if path.contains("process_material") {
        "particles"
    } else if path.contains("sky_material") {
        "sky"
    } else if node.is_class("FogVolume") {
        "fog"
    } else if node.is_class("Node3D") {
        "spatial"
    } else {
        "canvas_item"
    };
    shader.set_code(&["shader_type ", kind, ";\n"].concat());
}

/// `["reset", node, property]`. A property of a resource goes back to what its class starts
/// it with.
pub(super) fn reset(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, path) = (text(edit, 1)?, text(edit, 2)?);
    let node = placeable(scene, &at)?;
    let (holder, name) = nested::holder(scene, &node, &at, &path)?;
    named(&holder, &at, &name, &path)?;
    let refused = || refuse_property("unresettable", &at, &path);
    if path.contains(WITHIN) {
        let before = shown(&scene.root, &holder.get(name.as_str()));
        if drop_theme_item(&holder, &name) {
            let after = shown(&scene.root, &holder.get(name.as_str()));
            scene.row(&at, &path, before, after);
            return Ok(());
        }
        let initial = fresh(&holder.get_class().to_string()).ok_or_else(refused)?;
        let value = start(&initial.upcast(), &holder, &name).ok_or_else(refused)?;
        let done = give(scene, &holder, (&at, &name, &path), &value);
        return done.then_some(()).ok_or_else(refused);
    }
    let source = Source::of(scene, &node, &at)?;
    let done = source
        .value(&node, &name)
        .is_ok_and(|value| give(scene, &holder, (&at, &name, &path), &value));
    source.free();
    if !done {
        return Err(refused());
    }
    scene.reset.push((node, name));
    Ok(())
}

/// A property that was reset and that the scene would still write is refused.
pub(super) fn reset_kept(scene: &Scene) -> Result<(), Stop> {
    if scene.reset.is_empty() {
        return Ok(());
    }
    let written = written_by(&scene.root)?;
    for (node, name) in &scene.reset {
        // One that a later edit removed is gone.
        if !node.is_instance_valid() {
            continue;
        }
        let at = super::super::place(&scene.root, node);
        if written.get(&at).is_some_and(|names| names.contains(name)) {
            return Err(refuse_property("unresettable", &at, name));
        }
    }
    Ok(())
}

/// What a row of the list of properties says of `name`.
fn listed_row(
    scene: &Scene,
    name: &str,
    kind: &Kind,
    (value, inherited, overridden): (&Variant, String, bool),
) -> VarDictionary {
    let (count, classes) = match kind {
        Kind::Numbers(_, count) | Kind::Packed(_, count) => (count.to_string(), Vec::new()),
        Kind::Path(classes) | Kind::Paths(classes) | Kind::Node(classes) => {
            (String::new(), classes.clone())
        }
        Kind::Resource(classes) | Kind::Resources(classes) => (String::new(), fitting(classes)),
        _ => (String::new(), Vec::new()),
    };
    let new: Vec<&str> = match kind {
        Kind::Resource(_) => classes
            .iter()
            .filter(|held| creatable(held))
            .map(String::as_str)
            .collect(),
        _ => Vec::new(),
    };
    let mut row = VarDictionary::new();
    row.set("name", &name.to_variant());
    row.set("kind", &kind.word().to_variant());
    row.set("count", &count.to_variant());
    row.set("classes", &classes.join(",").to_variant());
    row.set("creatable", &new.join(",").to_variant());
    row.set("value", &shown(&scene.root, value).to_variant());
    row.set("inherited", &inherited.to_variant());
    row.set("overridden", &overridden.to_variant());
    row
}

/// The rows of a resource the scene holds at `outer`, each beside what its class starts with,
/// and after one that holds another of the scene's own, that one's, at any depth. `walked` are
/// the resources on the way, so that one which leads back to itself ends there.
fn within(
    scene: &Scene,
    outer: &str,
    resource: &Gd<Resource>,
    walked: &mut Vec<InstanceId>,
    rows: &mut VarArray,
) {
    if walked.contains(&resource.instance_id()) {
        return;
    }
    let Some(initial) = fresh(&resource.get_class().to_string()) else {
        return;
    };
    walked.push(resource.instance_id());
    let object = resource.clone().upcast::<Object>();
    let initial = initial.upcast::<Object>();
    for (name, item) in declared(&object) {
        // What every resource has of its own is not what it was made for.
        if name.starts_with("resource_") || number(&item, "type") == 0 {
            continue;
        }
        let value = resource.get(name.as_str());
        let held = match start(&initial, &object, &name) {
            Some(held) => (&value, shown(&scene.root, &held), !same(&value, &held)),
            None => (&value, String::from(NONE), true),
        };
        let said = [outer, ":", &name].concat();
        rows.push(&listed_row(scene, &said, &kind(&item), held).to_variant());
        if let Some(inner) = own(scene, &value) {
            within(scene, &said, &inner, walked, rows);
        }
    }
    walked.pop();
}

/// `["inspect", node]`: every property of the node, what it holds, what it would hold if the
/// scene said nothing and whether the scene writes it. A resource the scene holds itself is
/// followed by its own, and those of the resources of the scene that it holds.
pub(super) fn inspect(scene: &Scene, edit: &VarArray) -> Result<VarDictionary, Stop> {
    let at = text(edit, 1)?;
    let node = placeable(scene, &at)?;
    let written = written_by(&scene.root)?;
    let written = written.get(&at);
    let source = Source::of(scene, &node, &at)?;
    let mut rows = VarArray::new();
    for (name, item) in declared(&node.clone().upcast::<Object>()) {
        let value = node.get(name.as_str());
        let inherited = match source.value(&node, &name) {
            Ok(held) => shown(&scene.root, &held),
            Err(said) => String::from(said),
        };
        let over = written.is_some_and(|names| names.contains(&name));
        let held = (&value, inherited, over);
        rows.push(&listed_row(scene, &name, &kind(&item), held).to_variant());
        let held = own(scene, &value).filter(|_| over || source.from.is_empty());
        if let Some(held) = held {
            within(scene, &name, &held, &mut Vec::new(), &mut rows);
        }
    }
    let mut answer = VarDictionary::new();
    answer.set("properties", &rows.to_variant());
    answer.set("from", &source.from.to_variant());
    source.free();
    Ok(answer)
}
