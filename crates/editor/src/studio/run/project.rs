//! The engine project the game runs in, and the generated lines that belong
//! to nodes.

use crate::studio::project_settings::main_scene;
use builder::Generation;
use iced::futures::channel::oneshot;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// The engine's own variable for its executable, the one the bindings read.
pub(in crate::studio) const ENGINE: &str = "GDRUST_GODOT_BIN";

/// The variable that names the user's own engine project.
pub(in crate::studio) const OWN: &str = "FRAMEWORKS_PROJECT";

/// The engine the installer puts in the `godot` folder of `folder`.
pub(in crate::studio) fn beside(folder: &Path) -> Option<PathBuf> {
    let engine = folder.join("godot").join(crate::installation::ENGINE_FILE);
    engine.is_file().then_some(engine)
}

/// The engine of the distribution, or one the user put in a folder of `search`,
/// which is the value of `PATH`. The environment check judges its version.
fn searched(search: &OsStr) -> Option<PathBuf> {
    ["godot4", "godot"].into_iter().find_map(|name| {
        let mut held = std::env::split_paths(search).map(|folder| folder.join(name));
        held.find(|held| held.is_file())
    })
}

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Frameworks game\"\nrun/main_scene=\"res://run.tscn\"\n";

/// Adds one instance of every node class the contract of the installed generation names, then
/// starts the function called `start` when the document has one: the node is of the
/// development library.
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Run\" type=\"FrameworksSandbox\"]\n";

/// The scene of a preview: the node that shows what a class makes.
const PREVIEW_SCENE: &str =
    "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n";

/// A preview runs apart from every project: no autoload, no addon and no
/// extension but the library that was built.
const PREVIEW_PROJECT: &str = concat!(
    "config_version=5\n\n",
    "[application]\nconfig/name=\"Frameworks Construction Preview\"\nrun/main_scene=\"res://preview.tscn\"\n",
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
/// environment names, else the one the installer put beside the editor, else
/// one on `PATH`. A choice that is wrong is never silently replaced by another.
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
        None => std::env::current_exe()
            .ok()
            .and_then(|program| beside(program.parent()?))
            .or_else(|| searched(&std::env::var_os("PATH")?))
            .ok_or(
                "Choose the Godot 4.8 executable in File > Preferences to build and run the game",
            ),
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
            Self::Own(project) if main_scene(project.settings()).is_none() => Some(
                "The project has no main scene to run · project.godot sets no run/main_scene in [application]",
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

/// The project at `named`, or the sandbox at `sandbox` when none is.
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
        Game::Sandbox(dir) => {
            builder::sandbox(dir, &[("project.godot", PROJECT), ("run.tscn", SCENE)])?;
            builder::add_development(dir, &[]).map_err(io::Error::other)?;
        }
        Game::Preview(dir) => {
            builder::sandbox(
                dir,
                &[
                    ("project.godot", PREVIEW_PROJECT),
                    ("preview.tscn", PREVIEW_SCENE),
                ],
            )?;
            builder::add_development(dir, &[]).map_err(io::Error::other)?;
        }
    }
    let own = match game {
        Game::Own(project) => Some(project),
        Game::Sandbox(_) | Game::Preview(_) => None,
    };
    builder::install_for_run(generation, game.dir(), own, contract)
}

#[cfg(test)]
mod tests {
    use super::{beside, searched};
    use crate::storage::tests::Scratch;

    #[test]
    fn the_engine_the_installer_put_beside_the_editor_is_found()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = Scratch::named("engine")?;
        assert_eq!(beside(root.path()), None);
        let folder = root.path().join("godot");
        std::fs::create_dir(&folder)?;
        let engine = folder.join("Godot_v4.8-stable_linux.x86_64");
        std::fs::write(&engine, "")?;
        assert_eq!(beside(root.path()), Some(engine));
        Ok(())
    }

    #[test]
    fn an_engine_on_the_path_is_found_and_the_versioned_name_wins()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = Scratch::named("searched")?;
        let search = std::env::join_paths([root.path()])?;
        assert_eq!(searched(&search), None);
        for name in ["godot", "godot4"] {
            std::fs::write(root.path().join(name), "")?;
            assert_eq!(searched(&search), Some(root.path().join(name)));
        }
        Ok(())
    }
}
