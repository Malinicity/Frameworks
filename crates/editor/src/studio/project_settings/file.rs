//! `project.godot` as Project Settings reads it and as it writes it.

use super::{Choice, Held, images, limits, main_scene, quoted, text};
use crate::storage::{self, Base, Disk, Expect, Fs as _, StoreError, Warning, manifest};
use crate::studio::assets::resource_path;
use builder::{InputAction, LayerChange, Writer};
use compiler::WorldLimit;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const SETTINGS: &str = "project.godot";
/// The largest settings file the reader of the format takes.
const LARGEST: usize = 16 << 20;

pub(super) fn unread(why: &str) -> String {
    ["Cannot read project.godot: ", why].concat()
}

pub(super) fn unsaved(error: StoreError) -> String {
    // A game that runs from Frameworks keeps project.godot from being written until it stops.
    let held = match error {
        // The message before it already ends its own sentence.
        StoreError::Denied => " Stop the game if it is running: its run holds the file",
        _ => "",
    };
    ["Cannot save project.godot: ", error.message(), held].concat()
}

/// The settings file of the project in `root`, unless a link leads elsewhere.
fn file_of(root: &Path) -> Result<PathBuf, StoreError> {
    manifest::contained(&storage::resolve(root)?, Path::new(SETTINGS))
}

pub(super) fn read(root: &Path) -> Result<Held, String> {
    let file = file_of(root).map_err(|error| unread(error.message()))?;
    let bytes = Disk
        .read(&file, LARGEST)
        .map_err(|error| unread(storage::classify(&error).message()))?;
    // The one reader of the format says whether it is sound, and the name.
    let (name, _) = builder::summary(root).map_err(|error| unread(&error.to_string()))?;
    let base = Base::of(&bytes);
    let text = String::from_utf8(bytes).map_err(|_| unread(StoreError::NotText.message()))?;
    let cancel = AtomicBool::new(false);
    let said = |error: std::io::Error| error.to_string();
    let files = builder::project_files(root, &["tscn", "scn"], &cancel).map_err(said)?;
    let mut paths: Vec<_> = files
        .iter()
        .filter_map(|file| resource_path(root, file))
        .collect();
    let scene = match main_scene(&text) {
        None => Choice::Unset,
        // The engine names it by unique id: show the scene that has it.
        Some(named) if named.starts_with("uid://") => {
            let scenes = builder::Scenes::read(root, &cancel).map_err(said)?;
            let mut assets = scenes.assets().into_iter();
            let of = assets.find(|held| held.uid == named);
            Choice::Scene(of.map_or_else(|| String::from(named), |held| held.path))
        }
        Some(named) => Choice::Scene(String::from(named)),
    };
    if let Choice::Scene(current) = &scene
        && !paths.contains(current)
    {
        paths.push(current.clone());
    }
    paths.sort();
    let scenes = paths.into_iter().map(Choice::Scene);
    let actions = builder::input_actions(&text).map_err(|error| unread(&error.to_string()))?;
    let limits = limits::texts(&text);
    let images = images::texts(&text);
    let layers = builder::layer_names(&text);
    Ok(Held {
        base,
        text,
        limits,
        images,
        layers,
        name: name.into_iter().collect(),
        scene,
        choices: std::iter::once(Choice::Unset).chain(scenes).collect(),
        actions,
    })
}

/// The settings with the name and main scene the form changed, or nothing when
/// it changed neither.
pub(super) fn changed(held: &Held, name: &str, scene: &Choice) -> Result<Option<String>, String> {
    let said = |error: std::io::Error| ["Cannot save project.godot: ", &error.to_string()].concat();
    let mut made = held.text.clone();
    if name != held.name {
        let name = quoted(name.trim());
        made = text::with_entry(&made, text::NAME, Some(&name)).map_err(said)?;
    }
    if *scene != held.scene {
        let value = match scene {
            Choice::Unset => None,
            Choice::Scene(path) => Some(quoted(path)),
        };
        made = text::with_entry(&made, text::MAIN_SCENE, value.as_deref()).map_err(said)?;
    }
    Ok((made != held.text).then_some(made))
}

/// `made`, or else what was read, with the capacities of the world changed.
pub(super) fn limited(
    held: &Held,
    made: Option<String>,
    changes: &[(WorldLimit, Option<u32>)],
) -> Result<Option<String>, String> {
    if changes.is_empty() {
        return Ok(made);
    }
    let text = made.as_deref().map_or(held.text.as_str(), |made| made);
    let written = builder::with_world_limits(text, changes)
        .map_err(|error| ["Cannot save project.godot: ", &error.to_string()].concat())?;
    Ok((written != held.text).then_some(written))
}

/// `made`, or else what was read, with the layers of `changes` named.
pub(super) fn layered(
    held: &Held,
    made: Option<String>,
    changes: &[LayerChange],
) -> Result<Option<String>, String> {
    if changes.is_empty() {
        return Ok(made);
    }
    let text = made.as_deref().map_or(held.text.as_str(), |made| made);
    let written = builder::with_layer_names(text, changes)
        .map_err(|error| ["Cannot save project.godot: ", &error.to_string()].concat())?;
    Ok((written != held.text).then_some(written))
}

/// `made`, or else what was read, with the display settings of `changes`.
pub(super) fn displayed(
    held: &Held,
    made: Option<String>,
    changes: &[(String, builder::Json)],
) -> Result<Option<String>, String> {
    if changes.is_empty() {
        return Ok(made);
    }
    let text = made.as_deref().map_or(held.text.as_str(), |made| made);
    let written = builder::with_display(text, changes)
        .map_err(|error| ["Cannot save project.godot: ", &error.to_string()].concat())?;
    Ok((written != held.text).then_some(written))
}

/// `made`, or else what was read, with the images of `changes`, each a file of
/// the project in `root`.
pub(super) fn imaged(
    root: &Path,
    held: &Held,
    made: Option<String>,
    changes: &[(String, builder::Json)],
) -> Result<Option<String>, String> {
    if changes.is_empty() {
        return Ok(made);
    }
    let text = made.as_deref().map_or(held.text.as_str(), |made| made);
    let written = builder::with_application_images(root, text, changes)
        .map_err(|error| ["Cannot save project.godot: ", &error.to_string()].concat())?;
    Ok((written != held.text).then_some(written))
}

/// The text to publish: `made` with the input map, which may run the engine.
pub(super) fn composed(
    held: &Held,
    made: Option<String>,
    input: Option<&[InputAction]>,
    writer: &Writer,
) -> std::io::Result<String> {
    let made = match made {
        Some(made) => made,
        None => held.text.clone(),
    };
    match input {
        Some(actions) => builder::with_input(&made, actions, writer),
        None => Ok(made),
    }
}

pub(super) fn write(root: &Path, base: Base, made: &str) -> Result<Option<Warning>, String> {
    let file = file_of(root).map_err(unsaved)?;
    storage::publish(&Disk, &file, made.as_bytes(), Expect::Matches(base))
        .map(|published| published.warning)
        .map_err(|failed| unsaved(failed.error))
}
