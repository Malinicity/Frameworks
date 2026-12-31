//! Giving a property of a node the value a property of another node holds, as the Inspector's
//! Copy Value and Paste Value. A resource stays the one it is, unless another file holds it
//! inside, when the scene takes a copy of its own.

use super::super::super::super::dict::number;
use super::super::act::{find, placeable, text};
use super::super::{Scene, Stop, refuse_property};
use super::kinds::{Kind, declared, kind, of_classes};
use super::{empty, give, named, nested};
use godot::classes::{Node, Object, Resource};
use godot::prelude::*;

/// Whether the node `path` reaches from `from` is of `classes`; a path that reaches nothing
/// is taken as it is written.
fn reaches(from: &Gd<Node>, path: &Variant, classes: &[String]) -> bool {
    let Ok(path) = path.try_to::<NodePath>() else {
        return false;
    };
    let target = (!path.is_empty()).then(|| from.get_node_or_null(&path));
    let target = target.flatten();
    target.is_none_or(|node| of_classes(&node.upcast::<Object>(), classes))
}

/// The value as the property `item` declares takes it on `node`; nothing when it does not.
fn taken(node: &Gd<Node>, item: &VarDictionary, value: Variant) -> Option<Variant> {
    let declared = number(item, "type");
    let held = value.get_type();
    let same_type = declared == i64::from(held.ord());
    let text = matches!(held, VariantType::STRING | VariantType::STRING_NAME);
    let object = || value.try_to::<Gd<Object>>().ok();
    let fits = match kind(item) {
        Kind::Float if held == VariantType::INT => {
            return Some((value.try_to::<i64>().ok()? as f64).to_variant());
        }
        Kind::Text(VariantType::STRING_NAME) if text => {
            return Some(StringName::from(&value.stringify()).to_variant());
        }
        Kind::Text(_) if text => return Some(value.stringify().to_variant()),
        Kind::Resource(classes) => {
            empty(&value)
                || object().is_some_and(|held| {
                    of_classes(&held, &classes) && held.try_cast::<Resource>().is_ok()
                })
        }
        Kind::Node(classes) => {
            empty(&value)
                || object().is_some_and(|held| {
                    of_classes(&held, &classes) && held.try_cast::<Node>().is_ok()
                })
        }
        Kind::Path(classes) => same_type && reaches(node, &value, &classes),
        Kind::Paths(classes) => value.try_to::<Array<NodePath>>().is_ok_and(|paths| {
            let mut paths = paths.iter_shared();
            paths.all(|path| reaches(node, &path.to_variant(), &classes))
        }),
        // A property of no declared type takes any; an object held otherwise is not saved.
        Kind::Other if declared == i64::from(VariantType::NIL.ord()) => true,
        Kind::Other => same_type && held != VariantType::OBJECT,
        _ => same_type,
    };
    fits.then_some(value)
}

/// `["copy_property", from, node, property]`.
pub(in super::super) fn paste(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (source, at, path) = (text(edit, 1)?, text(edit, 2)?, text(edit, 3)?);
    let from = find(scene, &source)?;
    let node = placeable(scene, &at)?;
    let (read, name) = nested::holder(scene, &from, &source, &path)?;
    if !declared(&read).iter().any(|(held, _)| *held == name) {
        return Err(refuse_property("no_property", &source, &path));
    }
    let value = super::super::local::kept(scene, read.get(name.as_str()))?;
    let (holder, name) = nested::holder(scene, &node, &at, &path)?;
    let item = named(&holder, &at, &name, &path)?;
    let bad = || refuse_property("bad_value", &at, &path);
    let wanted = taken(&node, &item, value).ok_or_else(bad)?;
    scene
        .reset
        .retain(|(held, property)| *held != node || *property != path);
    let done = give(scene, &holder, (&at, &name, &path), &wanted);
    done.then_some(()).ok_or_else(bad)
}
