//! Composing a scene: nodes added, instanced, removed, renamed, moved and placed, on the copy,
//! in the order asked. What would not be saved as it was meant, or would leave something
//! pointing nowhere, is refused before the scene is written.

mod act;

use super::owners::{self, Owner};
use super::{instance_as, refs};
use godot::classes::Node;
use godot::classes::packed_scene::GenEditState;
use godot::prelude::*;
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

/// One row of what is shown.
struct Row {
    node: String,
    property: &'static str,
    before: String,
    after: String,
}

struct Scene {
    path: String,
    root: Gd<Node>,
    /// The nodes that come from the scene this one inherits.
    inherited: BTreeSet<i64>,
    rows: Vec<Row>,
}

impl Scene {
    fn row(&mut self, node: &str, property: &'static str, before: String, after: String) {
        self.rows.push(Row {
            node: node.to_owned(),
            property,
            before,
            after,
        });
    }
}

fn answer(scene: &Scene) -> VarDictionary {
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
    let mut answer = VarDictionary::new();
    answer.set("sets", &rows.to_variant());
    answer.set("files", &varray![scene.path.as_str()].to_variant());
    answer
}

fn run_on(scene: &mut Scene, edits: &VarArray) -> Result<(), Stop> {
    for edit in edits.iter_shared() {
        let edit = edit
            .try_to::<VarArray>()
            .map_err(|_| String::from("tool: an edit is not well formed"))?;
        // Each edit is held to what the scene said just before it.
        let references = refs::gather(&scene.root);
        let removed = act::make(scene, &edit)?;
        let broken = refs::broken(&scene.root, &references);
        for node in removed {
            node.free();
        }
        if let Some(broken) = broken {
            return Err(Stop::Refused(Refused {
                code: "referenced",
                fields: vec![
                    ("by", broken.by),
                    ("property", broken.property),
                    ("path", broken.path),
                ],
            }));
        }
    }
    Ok(())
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
    };
    let done = prepare(&mut scene)
        .and_then(|()| run_on(&mut scene, edits))
        .and_then(|()| {
            let owners = BTreeMap::from([(scene.path.clone(), Owner::Scene(scene.root.clone()))]);
            owners::save(&owners, GenEditState::MAIN).map_err(Stop::Failed)
        });
    let said = done.map(|()| answer(&scene));
    scene.root.free();
    said
}

fn prepare(scene: &mut Scene) -> Result<(), Stop> {
    owners::faithful(&scene.path, &scene.root)?;
    scene.inherited = act::inherited(&scene.path, &scene.root)?;
    Ok(())
}
