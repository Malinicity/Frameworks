//! What a graph calls to bind the cues of a game and to make what a cue is told.

use super::args::CueArgs;
use super::{bind_cue, unbind_cue};
use crate::report::report;
use godot::classes::PackedScene;
use godot::prelude::*;

/// Functions of no object: nothing of this class is ever made.
#[derive(GodotClass)]
#[class(no_init, base=RefCounted)]
pub struct CueLibrary {}

#[godot_api]
impl CueLibrary {
    /// Play `tag` with the scene, whose root is a CueNotify. A scene bound again
    /// replaces the old one. False, with the reason in the error list, when the
    /// tag is not declared or the scene cannot play a cue.
    #[func]
    pub fn bind(tag: StringName, scene: Option<Gd<PackedScene>>) -> bool {
        let tag = tag.to_string();
        let Some(scene) = scene else {
            report(&["GAS_Core: cue '", &tag, "' was bound to no scene."]);
            return false;
        };
        bind_cue(&tag, &scene)
    }

    /// False when nothing plays `tag`.
    #[func]
    pub fn unbind(tag: StringName) -> bool {
        unbind_cue(&tag.to_string())
    }

    /// What a cue of `tag` on `target` is told, as when it is played on it: the
    /// target is its instigator. The rest is set on what is returned. None,
    /// with the reason in the error list, when the tag is not declared.
    #[func]
    pub fn make_args(
        tag: StringName,
        target: Option<Gd<Node>>,
        magnitude: f64,
    ) -> Option<Gd<CueArgs>> {
        CueArgs::made(&tag.to_string(), target, magnitude)
    }
}
