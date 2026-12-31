//! Composing a scene: nodes added, instanced, removed, renamed, moved and placed, and their
//! properties set and reset, on the copy, in the order asked. What would not be saved as it was
//! meant, or would leave something pointing nowhere, is refused before the scene is written.

mod act;
mod bake;
mod cells;
mod class;
mod clips;
mod collision;
mod follow;
mod inheritance;
mod local;
mod planned;
mod property;
mod ragdoll;
mod route;

pub(super) use self::planned::Planned;

use super::owners::{self, Owner};
use super::{instance_as, refs};
use godot::classes::packed_scene::GenEditState;
use godot::classes::{Node, Resource};
use godot::global::printerr;
use godot::prelude::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Why an edit is not made. The word and the fields it needs are read by the application.
pub(super) struct Refused {
    pub(super) code: &'static str,
    pub(super) fields: Vec<(&'static str, String)>,
}

pub(super) enum Stop {
    Refused(Refused),
    Failed(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

fn refuse(code: &'static str, field: &'static str, value: &str) -> Stop {
    Stop::Refused(Refused {
        code,
        fields: vec![(field, value.to_owned())],
    })
}

fn refuse_property(code: &'static str, node: &str, property: &str) -> Stop {
    Stop::Refused(Refused {
        code,
        fields: vec![("node", node.to_owned()), ("property", property.to_owned())],
    })
}

/// One row of what is shown.
struct Row {
    node: String,
    property: String,
    before: String,
    after: String,
}

struct Scene {
    path: String,
    root: Gd<Node>,
    /// The nodes that come from the scene this one inherits.
    inherited: BTreeSet<i64>,
    rows: Vec<Row>,
    /// The properties that were reset and not set again, which the scene may not write.
    reset: Vec<(Gd<Node>, String)>,
    /// Each resource made unique, beside the copy every property that held it is given.
    copies: Vec<(Gd<Resource>, Gd<Resource>)>,
    /// What was read of each file of the disk an edit gave.
    read: RefCell<Vec<(String, Gd<Resource>)>>,
}

impl Scene {
    fn row(&mut self, node: &str, property: &str, before: String, after: String) {
        self.rows.push(Row {
            node: node.to_owned(),
            property: property.to_owned(),
            before,
            after,
        });
    }
}

fn rows(scene: &Scene) -> VarArray {
    let mut rows = VarArray::new();
    for held in &scene.rows {
        let mut row = VarDictionary::new();
        row.set("file", &scene.path.to_variant());
        row.set("node", &held.node.to_variant());
        row.set("property", &held.property.to_variant());
        row.set("before", &held.before.to_variant());
        row.set("after", &held.after.to_variant());
        rows.push(&row.to_variant());
    }
    rows
}

fn answer(scene: &Scene) -> VarDictionary {
    let mut answer = VarDictionary::new();
    answer.set("sets", &rows(scene).to_variant());
    answer.set("files", &varray![scene.path.as_str()].to_variant());
    answer
}

/// Make one edit, held to what the scene said just before it, and give back what it took out.
fn one(scene: &mut Scene, edit: &VarArray) -> Result<Vec<Gd<Node>>, Stop> {
    let mut references = refs::gather(&scene.root);
    let removed = act::make(scene, edit, &mut references)?;
    if let Some(broken) = refs::broken(&scene.root, &references) {
        for node in removed {
            node.free();
        }
        return Err(referenced(broken));
    }
    Ok(removed)
}

/// The refusal of a change that would leave a reference reaching something else or nothing.
pub(super) fn referenced(broken: refs::Broken) -> Stop {
    Stop::Refused(Refused {
        code: "referenced",
        fields: vec![
            ("by", broken.by),
            ("property", broken.property),
            ("path", broken.path),
        ],
    })
}

/// Tell the builder how far the work got: it waits for as long as it is told,
/// and says the last of these lines when it gives up.
pub(super) fn progress(told: &str) {
    // On the stream of the engine's errors, so that each follows the step that raised it.
    printerr(&[["FRAMEWORKS_PROGRESS ", told].concat().to_variant()]);
}

/// An edit's word and the names it was given first: the node, then the property.
fn named(edit: &VarArray) -> String {
    let texts = (0..edit.len().min(3))
        .filter_map(|at| edit.get(at))
        .filter(|held| held.get_type() == VariantType::STRING)
        .map(|held| held.to_string());
    texts.collect::<Vec<_>>().join(" ")
}

fn run_on(scene: &mut Scene, edits: &VarArray) -> Result<(), Stop> {
    let all = edits.len();
    for (at, edit) in edits.iter_shared().enumerate() {
        let edit = edit
            .try_to::<VarArray>()
            .map_err(|_| String::from("tool: an edit is not well formed"))?;
        let (at, all) = ((at + 1).to_string(), all.to_string());
        progress(&["edit ", &at, " of ", &all, " (", &named(&edit), ")"].concat());
        for node in one(scene, &edit)? {
            node.free();
        }
    }
    Ok(())
}

/// The item after the edits that asks for the properties of a node, or for a way across the
/// navigation meshes, when there is one: the scene is then looked at and not saved.
fn looked_at(edits: &VarArray) -> (VarArray, Option<VarArray>) {
    let mut made = VarArray::new();
    let mut looked = None;
    for item in edits.iter_shared() {
        let word = item.try_to::<VarArray>().ok().filter(|held| {
            held.get(0).is_some_and(|word| {
                let word = word.stringify().to_string();
                word == "inspect" || word == "route"
            })
        });
        match word {
            Some(held) => looked = Some(held),
            None => made.push(&item),
        }
    }
    (made, looked)
}

fn finish(scene: &mut Scene, edits: &VarArray) -> Result<VarDictionary, Stop> {
    let (edits, looked) = looked_at(edits);
    prepare(scene)?;
    progress("the scene is loaded");
    run_on(scene, &edits)?;
    property::reset_kept(scene)?;
    if let Some(looked) = looked {
        let route = looked
            .get(0)
            .is_some_and(|word| word.stringify() == "route");
        return if route {
            route::find(scene, &looked)
        } else {
            property::inspect(scene, &looked)
        };
    }
    let owners = BTreeMap::from([(scene.path.clone(), Owner::Scene(scene.root.clone()))]);
    progress("saving the scene");
    owners::save(&owners).map_err(Stop::Failed)?;
    progress("the scene is saved");
    Ok(answer(scene))
}

/// Apply `edits` to the copy of the scene at `path`, save it and say what was done.
pub(super) fn run(path: &str, edits: &VarArray) -> Result<VarDictionary, Stop> {
    act::admit(path)?;
    let root = instance_as(path, GenEditState::MAIN)?;
    let mut scene = Scene {
        path: path.to_owned(),
        root,
        inherited: BTreeSet::new(),
        rows: Vec::new(),
        reset: Vec::new(),
        copies: Vec::new(),
        read: RefCell::default(),
    };
    let said = finish(&mut scene, edits);
    scene.root.free();
    said
}

fn prepare(scene: &mut Scene) -> Result<(), Stop> {
    owners::faithful(&scene.path, &scene.root)?;
    scene.inherited = act::inherited(&scene.path, &scene.root)?;
    Ok(())
}
