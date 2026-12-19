//! The engine project the game runs in, and the generated lines that belong
//! to nodes.

use builder::Generation;
use iced::futures::channel::oneshot;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// The engine's own variable for its executable, the one the bindings read.
pub(in crate::studio) const ENGINE: &str = "GDRUST_GODOT_BIN";

/// The variable that names the user's own engine project.
pub(in crate::studio) const OWN: &str = "FRAMEWORKS_PROJECT";

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Frameworks game\"\nrun/main_scene=\"res://run.tscn\"\n";

/// The script of a preview, in its own project.
pub(in crate::studio) const PREVIEW_SCRIPT: &str = "preview.gd";

const SCENE: &str = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://run.gd\" id=\"1\"]\n\n[node name=\"Run\" type=\"Node\"]\nscript = ExtResource(\"1\")\n";

/// Adds one instance of every node class the compiled library registers, then
/// starts the function called `start` when the document has one.
const SCRIPT: &str = "extends Node\n\nfunc _ready():\n\tfor name in ClassDB.get_inheriters_from_class(\"Node\"):\n\t\tif ClassDB.class_get_api_type(name) == ClassDB.API_EXTENSION and ClassDB.can_instantiate(name):\n\t\t\tadd_child(ClassDB.instantiate(name))\n\tfor name in ClassDB.get_inheriters_from_class(\"RefCounted\"):\n\t\tif ClassDB.class_has_method(name, \"fault_kind\", true) and ClassDB.class_has_method(name, \"start\", true):\n\t\t\tClassDB.class_call_static(name, \"start\")\n";

/// A preview runs apart from every project: no autoload, no addon and no
/// extension but the library that was built.
const PREVIEW_PROJECT: &str = concat!(
    "config_version=5\n\n",
    "[application]\nconfig/name=\"Frameworks Construction Preview\"\n",
    "\n[rendering]\nrenderer/rendering_method=\"gl_compatibility\"\n"
);

/// A folder for one preview, which no earlier one has used.
pub(in crate::studio) fn preview_dir(state: &Path, request: u64) -> Result<PathBuf, String> {
    let made = SystemTime::now().duration_since(UNIX_EPOCH);
    let made = made.map_err(|error| error.to_string())?.as_nanos();
    let name = [
        "preview",
        &std::process::id().to_string(),
        &request.to_string(),
        &made.to_string(),
    ];
    let dir = state.join(name.join("-"));
    match dir.try_exists() {
        Ok(false) => Ok(dir),
        Ok(true) => Err(String::from("The folder of the preview is already taken")),
        Err(error) => Err(error.to_string()),
    }
}

/// The folder of one preview. It is removed when this is dropped, which is
/// after the engine that had its library open is gone.
#[derive(Debug)]
pub(in crate::studio) struct Scratch {
    dir: PathBuf,
    /// Told where the folder is, if it could not be removed.
    kept: OnceLock<oneshot::Sender<PathBuf>>,
}

impl Scratch {
    pub(in crate::studio) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            kept: OnceLock::new(),
        }
    }

    /// Hear of a folder that stays. Only the first to ask is told.
    pub(in crate::studio) fn watch(&self) -> Option<oneshot::Receiver<PathBuf>> {
        let (tell, told) = oneshot::channel();
        self.kept.set(tell).ok()?;
        Some(told)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if builder::discard(&self.dir).is_err()
            && let Some(tell) = self.kept.take()
        {
            drop(tell.send(std::mem::take(&mut self.dir)));
        }
    }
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
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::studio) enum Game {
    /// The user's own project: its main scene runs, as it is.
    Own(builder::Project),
    /// A project of the editor's own, for a document with no game around it.
    /// It adds one instance of every compiled node class and starts the
    /// function called `start`, so that a document can be tried alone.
    Sandbox(PathBuf),
    /// A project of one preview: the library and the script that shows what a
    /// class makes, and nothing of the game.
    Preview(PathBuf),
}

impl Game {
    pub(in crate::studio) fn dir(&self) -> &Path {
        match self {
            Self::Own(project) => project.dir(),
            Self::Sandbox(dir) | Self::Preview(dir) => dir,
        }
    }

    /// Why the game cannot be started, for one that can only be built yet.
    pub(in crate::studio) fn lacks(&self) -> Option<&'static str> {
        match self {
            Self::Own(project) if !has_main_scene(project.settings()) => Some(
                "The project has no main scene to run · build it, make a scene in Godot and set it in Project Settings > Application > Run",
            ),
            _ => None,
        }
    }

    /// The same kind of project at `dir`.
    pub(in crate::studio) fn at(&self, dir: PathBuf) -> Self {
        match self {
            Self::Own(project) => Self::Own(project.clone()),
            Self::Sandbox(_) => Self::Sandbox(dir),
            Self::Preview(_) => Self::Preview(dir),
        }
    }
}

/// The project to run: the one chosen in Settings, else the one
/// `FRAMEWORKS_PROJECT` names, or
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
    let project = builder::Project::capture(&dir)
        .map_err(|why| ["Cannot read project.godot: ", &why.to_string()].concat())?;
    Ok(Game::Own(project))
}

/// Whether `[application]` names a main scene by path or unique id.
fn has_main_scene(settings: &str) -> bool {
    let mut application = false;
    settings.lines().map(str::trim).any(|line| {
        if line.starts_with('[') {
            application = line == "[application]";
        }
        application
            && line
                .strip_prefix("run/main_scene=")
                .and_then(|value| value.strip_prefix('"')?.strip_suffix('"'))
                .is_some_and(|scene| {
                    ["res://", "uid://"].iter().any(|scheme| {
                        scene
                            .strip_prefix(scheme)
                            .is_some_and(|rest| !rest.is_empty())
                    })
                })
    })
}

/// Make the project load `generation` and return the installed library. The
/// user's project gets the installation and nothing else; the sandbox, which
/// this program owns, is written whole.
pub(in crate::studio) fn prepare(
    game: &Game,
    generation: &Generation,
    contract: &compiler::Contract,
) -> io::Result<builder::Installed> {
    match game {
        Game::Own(_) => {}
        Game::Sandbox(dir) => builder::sandbox(
            dir,
            &[
                ("project.godot", PROJECT),
                ("run.tscn", SCENE),
                ("run.gd", SCRIPT),
            ],
        )?,
        Game::Preview(dir) => builder::sandbox(
            dir,
            &[
                ("project.godot", PREVIEW_PROJECT),
                (PREVIEW_SCRIPT, super::PREVIEW),
            ],
        )?,
    }
    let own = match game {
        Game::Own(project) => Some(project),
        Game::Sandbox(_) | Game::Preview(_) => None,
    };
    builder::install_for_run(generation, game.dir(), own, contract)
}
