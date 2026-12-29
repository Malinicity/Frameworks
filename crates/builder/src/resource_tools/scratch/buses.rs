//! The audio buses of the project, in the copy a scene is worked on in. A node answers with
//! the first bus for one the engine does not have, and its scene is then saved without it.

use super::{BYTES, Inventory, follow, held_in, relative};
use crate::paths;
use crate::project::{Scenes, setting, unquoted};
use crate::store::StoreError;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Where the engine looks for the layout when no setting names another.
const LAYOUT: &str = "default_bus_layout.tres";

/// The file of the layout the project names, as `res://…`.
fn named(project: &Path) -> Result<Option<String>, StoreError> {
    let settings = paths::read(&held_in(project, "project.godot")?, BYTES)?;
    let text = settings.as_deref().map(String::from_utf8_lossy);
    let said = text
        .as_deref()
        .and_then(|text| setting(text, "audio", "buses/default_bus_layout").and_then(unquoted));
    let said = match said {
        Some(said) => said,
        None => ["res://", LAYOUT].concat(),
    };
    if !said.starts_with("uid://") {
        return Ok((!said.is_empty()).then_some(said));
    }
    let scenes = Scenes::read(project, &AtomicBool::new(false))?;
    let found = scenes.assets().into_iter().find(|held| held.uid == said);
    Ok(found.map(|held| held.path))
}

/// Lay the layout where the engine of the copy looks unasked. A project without one has
/// only the first bus, in the copy as in the game.
pub(super) fn lay(project: &Path, scratch: &Path, read: &mut Inventory) -> Result<(), StoreError> {
    let Some(named) = named(project)? else {
        return Ok(());
    };
    let inside = relative(&named)?;
    if !paths::present(&held_in(project, &inside)?)? {
        return Ok(());
    }
    follow(project, scratch, read, vec![inside.clone()])?;
    // Another spelling of the same name is the same file here.
    if !inside.eq_ignore_ascii_case(LAYOUT) {
        fs::copy(scratch.join(&inside), scratch.join(LAYOUT))?;
    }
    Ok(())
}
