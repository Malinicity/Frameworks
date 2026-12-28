//! The cue scenes the tables of a game declare. Their tags and paths are kept
//! when the game is installed, while the engine is still starting; the scenes
//! are loaded once the game runs: with the first frame of a component, or before
//! the first cue when that comes first.

use super::bind_scene;
use super::stage::with_stage;
use crate::report::report;
use crate::with_world;
use godot::classes::{PackedScene, ResourceLoader};
use godot::prelude::*;

/// Play each tag with the scene at its path, from the moment the game runs. What
/// was declared and is not loaded yet is replaced.
pub fn declare_cues(cues: &'static [(&'static str, &'static str)]) {
    with_stage(|stage| stage.declared = Some(cues));
}

pub(super) fn waiting() -> bool {
    with_stage(|stage| stage.declared.is_some())
}

/// Bind what waits. While the world cannot be asked for its tags it goes on
/// waiting. A scene that cannot be bound is said and left out.
pub(super) fn load_declared() {
    if !waiting() || with_world(|_| ()).is_err() {
        return;
    }
    // Taken first: what a scene runs while it is made may ask for cues.
    let Some(cues) = with_stage(|stage| stage.declared.take()) else {
        return;
    };
    let mut loader = ResourceLoader::singleton();
    for (tag, path) in cues {
        let at = GString::from(*path);
        if !loader.exists(&at) {
            report(&[
                "GAS_Core: the scene of cue '",
                tag,
                "' is not there: ",
                path,
            ]);
            continue;
        }
        let held = loader.load(&at);
        let Some(scene) = held.and_then(|held| held.try_cast::<PackedScene>().ok()) else {
            report(&[
                "GAS_Core: the file of cue '",
                tag,
                "' is not a scene: ",
                path,
            ]);
            continue;
        };
        bind_scene(tag, &scene);
    }
}
