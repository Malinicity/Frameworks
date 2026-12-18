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

/// The variable that names the user's own engine project.
const OWN: &str = "FRAMEWORKS_PROJECT";

const LISTED: &str = "res://frameworks_game.gdextension";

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

/// The engine executable: the one chosen in Settings, else the one the
/// environment names. A choice that is wrong is never silently replaced by
/// the other.
pub(crate) fn engine(chosen: Option<&Path>) -> Result<PathBuf, &'static str> {
    if let Some(path) = chosen {
        return if path.is_file() {
            Ok(path.to_path_buf())
        } else {
            Err("The engine chosen in Settings is not a file · open File > Preferences")
        };
    }
    match std::env::var_os(ENGINE) {
        Some(path) if Path::new(&path).is_file() => Ok(PathBuf::from(path)),
        Some(_) => Err("GDRUST_GODOT_BIN does not name a file"),
        None => {
            Err("Choose the Godot 4.8 executable in File > Preferences to build and run the game")
        }
    }
}

/// The engine project Run starts.
#[derive(Debug, Eq, PartialEq)]
pub(in crate::studio) enum Game {
    /// The user's own project: its main scene runs, as it is.
    Own(PathBuf),
    /// A project of the editor's own, for a document with no game around it.
    /// It adds one instance of every compiled node class and starts the
    /// function called `start`, so that a document can be tried alone.
    Sandbox(PathBuf),
}

impl Game {
    pub(in crate::studio) fn dir(&self) -> &Path {
        match self {
            Self::Own(dir) | Self::Sandbox(dir) => dir,
        }
    }
}

/// The project to run: the one chosen in Settings, else the one
/// `FRAMEWORKS_PROJECT` names, which must have a main scene of its own, or
/// the sandbox at `sandbox`.
pub(in crate::studio) fn game(chosen: Option<&Path>, sandbox: PathBuf) -> Result<Game, String> {
    let named = match chosen {
        Some(path) => Some(path.as_os_str().to_owned()),
        None => std::env::var_os(OWN),
    };
    game_of(named, sandbox)
}

pub(in crate::studio) fn game_of(
    named: Option<std::ffi::OsString>,
    sandbox: PathBuf,
) -> Result<Game, String> {
    let Some(named) = named else {
        return Ok(Game::Sandbox(sandbox));
    };
    let dir = PathBuf::from(named);
    let settings = fs::read_to_string(dir.join("project.godot")).map_err(|_| {
        String::from("The project folder does not hold an engine project (no project.godot)")
    })?;
    let main = settings.lines().any(|line| {
        line.trim_start().starts_with("run/main_scene=") && !line.trim_end().ends_with("=")
    });
    if main {
        Ok(Game::Own(dir))
    } else {
        Err(String::from("The project has no main scene to run"))
    }
}

/// Make the project load `generation`. The user's project gets the library
/// and its registration and nothing else; the sandbox is written whole.
pub(super) fn prepare(game: &Game, generation: &Generation) -> io::Result<()> {
    let project = game.dir();
    fs::create_dir_all(project.join(".godot"))?;
    builder::install(generation, project)?;
    list(project)?;
    if let Game::Sandbox(_) = game {
        fs::write(project.join("project.godot"), PROJECT)?;
        fs::write(project.join("run.tscn"), SCENE)?;
        fs::write(project.join("run.gd"), SCRIPT)?;
        fs::write(project.join("entry.gd"), ENTRY)?;
    }
    Ok(())
}

/// Register the library with the engine without waiting for an import, and
/// without disturbing what else the project registered.
pub(super) fn list(project: &Path) -> io::Result<()> {
    let file = project.join(".godot/extension_list.cfg");
    let held = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if held.lines().any(|line| line.trim() == LISTED) {
        return Ok(());
    }
    let mut text = held;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(LISTED);
    text.push('\n');
    fs::write(file, text)
}

/// Every line of generated source that a node produced, once.
pub(super) fn sites(generated: &Generated, crate_dir: &Path) -> Vec<Site> {
    let mut found: Vec<Site> = Vec::new();
    for (id, origin) in generated.map.sites.iter() {
        let Origin::Node {
            document,
            graph,
            node,
            ..
        } = origin
        else {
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
            target: Target::Node {
                document: *document,
                graph: *graph,
                node: *node,
            },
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
