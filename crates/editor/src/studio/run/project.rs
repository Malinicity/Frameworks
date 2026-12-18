//! The engine project the game runs in, and the generated lines that belong
//! to nodes.

use super::super::build::Target;
use builder::Generation;
use compiler::{Generated, Origin};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The engine's own variable for its executable, the one the bindings read.
const ENGINE: &str = "GDRUST_GODOT_BIN";

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Frameworks game\"\nrun/main_scene=\"res://run.tscn\"\n";

const SCENE: &str = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://run.gd\" id=\"1\"]\n\n[node name=\"Run\" type=\"Node\"]\nscript = ExtResource(\"1\")\n";

/// Adds one instance of every node class the compiled library registers, then
/// starts the function called `start` when the document has one.
const SCRIPT: &str = "extends Node\n\nfunc _ready():\n\tfor name in ClassDB.get_inheriters_from_class(\"Node\"):\n\t\tif ClassDB.class_get_api_type(name) == ClassDB.API_EXTENSION and ClassDB.can_instantiate(name):\n\t\t\tadd_child(ClassDB.instantiate(name))\n\tif ClassDB.class_has_method(\"Functions\", \"start\", true):\n\t\tload(\"res://entry.gd\").new().go()\n";

/// Kept apart so that a document without `main` never parses it.
const ENTRY: &str = "extends RefCounted\n\nfunc go():\n\tFunctions.start()\n";

/// A line of generated source that a node produced.
#[derive(Clone, Debug)]
pub(super) struct Site {
    /// The generated file, lowercase with `/`, as the compiler names it.
    pub(super) file: String,
    pub(super) line: u32,
    pub(super) target: Target,
    /// The file as the debugger is told, with the full path.
    pub(super) path: String,
}

pub(super) fn engine() -> Result<PathBuf, &'static str> {
    match std::env::var_os(ENGINE) {
        Some(path) if Path::new(&path).is_file() => Ok(PathBuf::from(path)),
        Some(_) => Err("GDRUST_GODOT_BIN does not name a file"),
        None => Err("Set GDRUST_GODOT_BIN to the Godot 4.8 executable to run the game"),
    }
}

/// Make `project` an engine project that loads `generation` and runs the
/// compiled classes.
pub(super) fn prepare(project: &Path, generation: &Generation) -> io::Result<()> {
    fs::create_dir_all(project.join(".godot"))?;
    builder::install(generation, project)?;
    fs::write(project.join("project.godot"), PROJECT)?;
    fs::write(project.join("run.tscn"), SCENE)?;
    fs::write(project.join("run.gd"), SCRIPT)?;
    fs::write(project.join("entry.gd"), ENTRY)?;
    fs::write(
        project.join(".godot/extension_list.cfg"),
        "res://frameworks_game.gdextension\n",
    )?;
    Ok(())
}

/// Every line of generated source that a node produced, once.
pub(super) fn sites(generated: &Generated, crate_dir: &Path) -> Vec<Site> {
    let mut found: Vec<Site> = Vec::new();
    for (id, origin) in generated.map.sites.iter() {
        let Origin::Node { graph, node, .. } = origin else {
            continue;
        };
        let Some((file, line)) = generated.position_of(id.number()) else {
            continue;
        };
        let file = file.replace('\\', "/").to_lowercase();
        if found
            .iter()
            .any(|held| held.file == file && held.line == line)
        {
            continue;
        }
        let path = crate_dir.join(file.replace('/', "\\"));
        found.push(Site {
            path: path.to_string_lossy().into_owned(),
            file,
            line,
            target: Target::Node(*graph, *node),
        });
    }
    found
}

/// The node whose code is at `line` of the file the debugger reports.
pub(super) fn node_at(sites: &[Site], file: &str, line: u32) -> Option<Target> {
    let file = file.replace('\\', "/").to_lowercase();
    sites
        .iter()
        .find(|held| held.line == line && file.ends_with(&held.file))
        .map(|held| held.target)
}
