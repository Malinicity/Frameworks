//! Project Settings as the machine interface reads and changes them.

use super::{Choice, UNNAMED, changed, composed, displayed, imaged, layered, limited, read, write};
use crate::storage::Base;
use builder::{InputAction, Json, LayerChange, LayerNames, Writer};
use compiler::WorldLimit;
use std::path::Path;

/// The settings as the machine interface reads them.
pub(crate) struct Shown {
    pub(crate) base: Base,
    pub(crate) name: String,
    pub(crate) main_scene: Option<String>,
    pub(crate) scenes: Vec<String>,
    pub(crate) actions: Vec<InputAction>,
    /// The chosen capacities of the world, as the file writes them.
    pub(crate) limits: Vec<(WorldLimit, String)>,
    /// The layers that have a name.
    pub(crate) layers: LayerNames,
    /// The display settings the file writes, by the engine's key.
    pub(crate) display: Vec<(String, Json)>,
    /// The images of the game the file names, by the engine's key.
    pub(crate) application: Vec<(String, Json)>,
}

pub(crate) fn shown_settings(root: &Path) -> Result<Shown, String> {
    let held = read(root)?;
    let scene = |choice: &Choice| match choice {
        Choice::Unset => None,
        Choice::Scene(path) => Some(path.clone()),
    };
    Ok(Shown {
        base: held.base,
        main_scene: scene(&held.scene),
        scenes: held.choices.iter().filter_map(scene).collect(),
        name: held.name,
        actions: held.actions,
        limits: held.limits.into_iter().collect(),
        layers: held.layers,
        display: builder::display_settings(&held.text),
        application: builder::application_images(&held.text),
    })
}

/// Why the settings were left as they were.
pub(crate) enum Kept {
    /// The file is not the one the change was made from.
    Stale,
    Refused(String),
    Failed(String),
}

/// What is to become of the settings; `None` leaves that one as it is.
pub(crate) struct Asked<'a> {
    pub(crate) name: Option<&'a str>,
    pub(crate) main_scene: Option<Option<&'a str>>,
    /// The whole input map as it is to be.
    pub(crate) input: Option<Vec<InputAction>>,
    /// The layers to name; one not listed stays.
    pub(crate) layers: Vec<LayerChange>,
    /// The display settings to write; one not listed stays.
    pub(crate) display: Vec<(String, Json)>,
    /// The images to name or, with null, to leave to the engine.
    pub(crate) application: Vec<(String, Json)>,
}

/// What the dialog writes, from the file at `expected`. Whether anything
/// changes is answered. `writer` is what new input events take. The capacities
/// of the world named in `limits` are written, each left to the core when `None`.
pub(crate) fn change_settings(
    root: &Path,
    expected: Base,
    asked: Asked,
    limits: &[(WorldLimit, Option<u32>)],
    writer: &Writer,
    dry_run: bool,
) -> Result<bool, Kept> {
    let held = read(root).map_err(Kept::Failed)?;
    if held.base != expected {
        return Err(Kept::Stale);
    }
    let name = asked.name.map_or(held.name.as_str(), |name| name);
    if name != held.name && name.trim().is_empty() {
        return Err(Kept::Refused(String::from(UNNAMED)));
    }
    let scene = asked.main_scene.map_or_else(
        || held.scene.clone(),
        |scene| scene.map_or(Choice::Unset, |path| Choice::Scene(path.to_owned())),
    );
    if !held.choices.contains(&scene) {
        let why = "The main scene is a scene of the project, or none";
        return Err(Kept::Refused(String::from(why)));
    }
    let actions = match asked.input {
        Some(actions) => actions,
        None => held.actions.clone(),
    };
    let made = changed(&held, name, &scene).map_err(Kept::Failed)?;
    // A capacity outside its range is a refusal, not a failure to write.
    let made = limited(&held, made, limits).map_err(Kept::Refused)?;
    let made = layered(&held, made, &asked.layers).map_err(Kept::Refused)?;
    let made = displayed(&held, made, &asked.display).map_err(Kept::Refused)?;
    let made = imaged(root, &held, made, &asked.application).map_err(Kept::Refused)?;
    let input = (actions != held.actions).then_some(actions.as_slice());
    if made.is_none() && input.is_none() {
        return Ok(false);
    }
    let made = composed(&held, made, input, writer).map_err(|error| {
        let why = error.to_string();
        if error.kind() == std::io::ErrorKind::InvalidInput {
            Kept::Refused(why)
        } else {
            Kept::Failed(why)
        }
    })?;
    if !dry_run {
        write(root, held.base, &made).map_err(Kept::Failed)?;
    }
    Ok(true)
}
