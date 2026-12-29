//! A new scene of one node, of any class of nodes the stored catalog knows, for
//! `compose_scene` to build on. It starts no engine.

use super::access::Workspace;
use super::catalog;
use super::compile::Compiled;
use super::contract::{Code, Refusal, Revision, Verb, text};
use super::params::{Params, wrong};
use super::project::whole;
use super::tools::inside;
use crate::storage::{self, Base, Disk, Expect, StoreError};
use builder::Json;
use std::fs;
use visual::catalog::Catalog;
use visual::semantic::{ClassSort, Symbols};

/// What the engine does not take in the name of a node.
const REFUSED_IN_NAMES: &str = ".:@/\\\"%";
/// The class every node of a scene is of.
const NODE: &str = "Node";

fn is_node(name: &str, lineage: &[Box<str>]) -> bool {
    name == NODE || lineage.iter().any(|held| &**held == NODE)
}

/// Whether objects of the class `name` of a document are nodes; `None` when the
/// document declares no such class that can be made.
fn made_node(symbols: &Symbols, name: &str) -> Option<bool> {
    let mut classes = symbols.classes.iter();
    let class = classes.find(|held| &*held.name == name && held.sort == ClassSort::Concrete)?;
    let mut current = class.id;
    let steps = symbols.classes.len() + symbols.imports.len() + symbols.natives.len();
    for _ in 0..=steps {
        if let Some(native) = symbols.native(current) {
            return Some(is_node(&native.name, &native.lineage));
        }
        match symbols.superclass(current) {
            Some(next) => current = next,
            // A class that states no base is a node, unless it is an ability.
            None => return Some(symbols.class(current).is_some_and(|held| !held.ability)),
        }
    }
    Some(false)
}

fn root_class(workspace: &Workspace, class: &str, catalog: &Catalog) -> Result<bool, Refusal> {
    let engine = catalog.owner(class);
    if engine.is_some_and(|held| held.creatable && is_node(&held.name, &held.lineage)) {
        return Ok(true);
    }
    let documents = whole(workspace)?;
    let mut declared = documents
        .iter()
        .filter_map(|held| made_node(held.symbols(), class));
    Ok(declared.next() == Some(true))
}

/// `create_scene`.
pub(super) fn create(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let scene = params.text("scene")?;
    let class = params.text("class")?;
    let name = params.text("name")?;
    let dry_run = params.flag("dry_run")? == Some(true);
    params.end()?;
    inside(workspace, &scene)?;
    let relative = scene.strip_prefix("res://");
    // Windows would split on `\`, and the engine would not.
    let relative = relative.filter(|held| held.ends_with(".tscn") && !held.contains('\\'));
    let relative = relative.ok_or_else(|| wrong("scene", "a scene of text, as res://….tscn"))?;
    let refused = |held: char| held.is_control() || REFUSED_IN_NAMES.contains(held);
    if name.is_empty() || name.chars().any(refused) {
        return Err(wrong("name", "a name a node may have"));
    }
    let offers = catalog::open(workspace)?;
    if !root_class(workspace, &class, offers.catalog())? {
        let why = "a class of the engine, of an extension as sync_catalog last read them or of a \
                   document, whose objects are nodes";
        return Err(wrong("class", why));
    }
    let path = workspace.locate_for_writing(relative)?;
    let there = || {
        let message = [&scene, " is already there"].concat();
        Refusal::new(Code::AlreadyExists, message)
    };
    if path.exists() {
        return Err(there());
    }
    workspace.as_on_disk(relative)?;
    let written = [
        "[gd_scene format=3]\n\n[node name=\"",
        &name,
        "\" type=\"",
        &class,
        "\"]\n",
    ]
    .concat();
    if !dry_run {
        let failed = |why: &dyn std::fmt::Display| {
            let message = [&scene, ": ", &why.to_string()].concat();
            Refusal::new(Code::WriteFailed, message)
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| failed(&error))?;
        }
        let done = storage::publish(&Disk, &path, written.as_bytes(), Expect::Absent);
        done.map_err(|refusal| match refusal.error {
            StoreError::Exists | StoreError::Changed => there(),
            other => failed(&other.said()),
        })?;
    }
    let result = Vec::from([
        ("scene", text(&scene)),
        ("revision", Revision(Base::of(written.as_bytes())).json()),
        ("written", Json::Bool(!dry_run)),
    ]);
    Ok(Compiled::of(Verb::CreateScene, false, result))
}
