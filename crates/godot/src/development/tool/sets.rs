//! What a tool says it would change: each change checked against the object that would take it,
//! and the whole of it applied to the copy.

use super::super::dict::{number, text};
use super::place;
use godot::classes::{Node, Object};
use godot::prelude::*;
use godot::register::info::PropertyUsageFlags;

/// One change of a property, with what the tool said it held and will hold.
pub(super) struct Set {
    pub(super) object: Gd<Object>,
    pub(super) name: String,
    pub(super) before: Variant,
    pub(super) after: Variant,
    /// The file that keeps the object.
    pub(super) file: String,
    /// The place of the node in the scene; of a resource, `::id` inside its file or empty.
    pub(super) node: String,
}

pub(super) fn same(one: &Variant, other: &Variant) -> bool {
    one.get_type() == other.get_type() && one == other
}

/// A value as it is now: a list or a dictionary is shared until it is copied.
fn kept(value: &Variant) -> Variant {
    match value.get_type() {
        VariantType::ARRAY | VariantType::DICTIONARY => {
            value.call("duplicate", &[true.to_variant()])
        }
        _ => value.clone(),
    }
}

/// Whether `object` has a persistent property of that name that may be set.
fn writable(object: &Gd<Object>, name: &str) -> bool {
    for item in object.get_property_list().iter_shared() {
        if text(&item, "name") == name {
            let usage = number(&item, "usage");
            let stored = usage & PropertyUsageFlags::STORAGE.ord() as i64 != 0;
            return stored && usage & PropertyUsageFlags::READ_ONLY.ord() as i64 == 0;
        }
    }
    false
}

/// A change of the plan, checked against the scene it is for.
fn checked(change: &VarArray, root: Option<&Gd<Node>>, scene: &str) -> Result<Set, String> {
    let at = |index: usize| {
        change
            .get(index)
            .ok_or_else(|| String::from("The tool planned a change that is not well formed"))
    };
    let object: Gd<Object> = at(1)?
        .try_to()
        .map_err(|_| String::from("Something the tool changes is gone"))?;
    let name = at(2)?.stringify().to_string();
    if object.has_method("_set") || object.has_method("_get") {
        return Err(String::from(
            "The object has a script that takes over its properties",
        ));
    }
    let (file, node) = if let Ok(node) = object.clone().try_cast::<Node>() {
        let root =
            root.ok_or_else(|| String::from("The tool changes a node, and no scene was given"))?;
        if !(node == *root || root.is_ancestor_of(&node)) {
            return Err(String::from(
                "The tool changes a node that is not in the scene",
            ));
        }
        (scene.to_owned(), place(root, &node))
    } else if let Ok(resource) = object.clone().try_cast::<Resource>() {
        let path = resource.get_path().to_string();
        // A resource inside a file keeps its id, so that two of them are told apart.
        let (base, inner) = match path.split_once("::") {
            Some((base, id)) => (base, ["::", id].concat()),
            None => (path.as_str(), String::new()),
        };
        if !base.starts_with("res://") {
            return Err(String::from(
                "The tool changes a resource that is not of this project",
            ));
        }
        (base.to_owned(), inner)
    } else {
        return Err(String::from(
            "The tool changes something that is neither a node nor a resource",
        ));
    };
    if !writable(&object, &name) {
        return Err([&name, " cannot be set: it is read only or is not kept"].concat());
    }
    let (before, after) = (at(3)?, at(4)?);
    if !same(&object.get(name.as_str()), &before) {
        return Err([&name, " changed since the tool looked at it"].concat());
    }
    Ok(Set {
        object,
        name,
        before,
        after,
        file,
        node,
    })
}

/// A row of the report: how much it matters, what it is about and what it says.
pub(super) struct Report {
    pub(super) severity: String,
    pub(super) asset: String,
    pub(super) message: String,
}

/// Everything the tool said, ready to be done.
pub(super) struct Plan {
    pub(super) sets: Vec<Set>,
    pub(super) moves: Vec<(String, String)>,
    pub(super) reports: Vec<Report>,
}

pub(super) fn planned(
    said: &VarArray,
    root: Option<&Gd<Node>>,
    scene: &str,
) -> Result<Plan, String> {
    let list = said
        .get(1)
        .and_then(|value| value.try_to::<VarArray>().ok())
        .ok_or_else(|| String::from("The tool left a plan that is not well formed"))?;
    let (mut sets, mut moves, mut reports) = (Vec::new(), Vec::new(), Vec::new());
    for change in list.iter_shared() {
        let change: VarArray = change
            .try_to()
            .map_err(|_| String::from("The tool left a plan that is not well formed"))?;
        let kind = change.get(0).map(|value| value.stringify().to_string());
        match kind.as_deref() {
            Some("set") => sets.push(checked(&change, root, scene)?),
            Some("move") => {
                let at =
                    |index: usize| change.get(index).map(|value| value.stringify().to_string());
                let (Some(from), Some(to)) = (at(1), at(2)) else {
                    return Err(String::from(
                        "The tool planned a move that is not well formed",
                    ));
                };
                moves.push((from, to));
            }
            Some("report") => {
                let at =
                    |index: usize| change.get(index).map(|value| value.stringify().to_string());
                let (Some(severity), Some(asset), Some(message)) = (at(1), at(2), at(3)) else {
                    return Err(String::from("The tool made a row that is not well formed"));
                };
                reports.push(Report {
                    severity,
                    asset,
                    message,
                });
            }
            _ => return Err(String::from("The tool planned something it cannot do")),
        }
    }
    Ok(Plan {
        sets,
        moves,
        reports,
    })
}

/// Set every property, and read each back. What cannot be set whole stays a refusal: the copy is
/// thrown away with the temporary project.
pub(super) fn apply(sets: &[Set]) -> Result<(), String> {
    for held in sets {
        let mut object = held.object.clone();
        object.set(held.name.as_str(), &kept(&held.after));
        if !same(&object.get(held.name.as_str()), &held.after) {
            return Err(["Could not set ", &held.name].concat());
        }
    }
    Ok(())
}
