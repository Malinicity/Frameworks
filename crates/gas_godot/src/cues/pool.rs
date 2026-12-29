//! The nodes of cue scenes: made, handed out, and kept for the next time once they are over.

use super::notify::CueNotify;
use super::stage::{Presenter, with_stage};
use crate::report::report;
use gas_core::tags::TagId;
use godot::classes::{CanvasItem, Node3D, PackedScene};
use godot::prelude::*;

/// A new node of the scene bound to `name`, outside the tree.
pub(super) fn make(name: &StringName, scene: &Gd<PackedScene>) -> Option<Gd<CueNotify>> {
    let raw = scene.instantiate()?;
    let Ok(mut cue) = raw.clone().try_cast::<CueNotify>() else {
        report(&[
            "GAS_Core: the root of the scene of cue '",
            &name.to_string(),
            "' must be a CueNotify.",
        ]);
        let raw = raw;
        raw.free();
        return None;
    };
    let mut held = cue.bind_mut();
    held.gameplay_cue_tag = name.clone();
    held.origin = Some(scene.clone());
    drop(held);
    Some(cue)
}

pub(super) fn acquire(tag: TagId) -> Option<Gd<CueNotify>> {
    let kept = with_stage(|stage| stage.take_pooled(tag));
    if let Some(cue) = kept {
        set_state(&cue, true);
        return Some(cue);
    }
    let (name, scene) = with_stage(|stage| {
        stage
            .binding(tag)
            .and_then(|binding| match &binding.presenter {
                Presenter::Scene(scene) => Some((binding.name.clone(), scene.clone())),
                Presenter::Handler(_) => None,
            })
    })?;
    let made = make(&name, &scene)?;
    set_state(&made, true);
    Some(made)
}

/// A cue that is not playing neither runs nor shows.
pub(super) fn set_state(cue: &Gd<CueNotify>, active: bool) {
    let mut node = cue.clone().upcast::<Node>();
    node.set_process_mode(if active {
        godot::classes::node::ProcessMode::INHERIT
    } else {
        godot::classes::node::ProcessMode::DISABLED
    });
    for child in node.get_children().iter_shared() {
        if let Ok(mut visual) = child.clone().try_cast::<CanvasItem>() {
            visual.set_visible(active);
        } else if let Ok(mut spatial) = child.try_cast::<Node3D>() {
            spatial.set_visible(active);
        }
    }
}

/// A cue made from `origin` that is over goes back to wait, or goes for good when its scene
/// was replaced meanwhile.
pub(super) fn finished(cue: &Gd<CueNotify>, tag: &StringName, origin: &Gd<PackedScene>) {
    with_stage(|stage| {
        stage
            .playbacks
            .end_where(|running| running.node.as_ref() == Some(cue));
    });
    let current = with_stage(|stage| {
        stage
            .binding_named(tag)
            .and_then(|binding| match &binding.presenter {
                Presenter::Scene(scene) => Some(scene.clone()),
                Presenter::Handler(_) => None,
            })
    });
    let node = cue.clone().upcast::<Node>();
    if current.as_ref() != Some(origin) {
        node.clone().queue_free();
        return;
    }
    if let Some(mut parent) = node.get_parent() {
        parent.remove_child(&node);
    }
    if !cue.is_instance_valid() || cue.is_queued_for_deletion() {
        return;
    }
    set_state(cue, false);
    with_stage(|stage| stage.give(tag, cue.clone()));
}

/// Scenes that want cues made ahead of time, with how many are missing.
pub(super) fn scenes_to_fill() -> Vec<(StringName, Gd<PackedScene>, usize)> {
    with_stage(|stage| {
        let mut wanted = Vec::new();
        for binding in &stage.bindings {
            let Presenter::Scene(scene) = &binding.presenter else {
                continue;
            };
            let Some(flags) = stage.catalog.flags(binding.tag) else {
                continue;
            };
            let missing = (flags.preallocate as usize).saturating_sub(binding.pooled.len());
            if missing > 0 {
                wanted.push((binding.name.clone(), scene.clone(), missing));
            }
        }
        wanted
    })
}
