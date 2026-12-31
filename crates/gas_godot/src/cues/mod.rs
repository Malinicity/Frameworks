//! Cue presentation: what a cue of the core looks and sounds like in the
//! engine. A tag is bound to a scene whose root is a [`CueNotify`], by code, by
//! a graph through [`CueLibrary`] or by the rows of a table ([`declare_cues`]),
//! or to a handler written in Rust. Finished scenes are kept for the next time.

mod args;
mod declared;
mod effects;
mod hooks;
mod library;
mod notify;
mod play;
mod pool;
mod present;
mod spawn;
mod stage;

pub use args::CueArgs;
pub use declared::declare_cues;
pub use effects::{CueAttenuation, CueEffectSet, CuePlacement, PlacementMode};
pub use hooks::HOOKS_NODE;
pub use library::CueLibrary;
pub use notify::CueNotify;

use declared::load_declared;
pub(crate) use present::present;
pub(crate) use stage::clear;

use crate::report::report;
use crate::{actor, find_for_node, with_world};
use gas_core::cues::CueFlags;
use gas_core::signals::CueParams;
use gas_core::tags::TagId;
use godot::classes::PackedScene;
use godot::prelude::*;
use stage::{Presenter, with_stage};
use std::rc::Rc;

/// The method of a target that is told what is played on it.
pub const TARGET_METHOD: &str = "handle_gameplay_cue";

/// What a target is told with [`TARGET_METHOD`].
pub mod event {
    pub const EXECUTED: i64 = 0;
    pub const ON_ACTIVE: i64 = 1;
    pub const WHILE_ACTIVE: i64 = 2;
    pub const REMOVED: i64 = 3;
}

/// A cue played by code. Every moment has a default that does nothing.
pub trait CueHandler {
    fn on_execute(&self, _args: &Gd<CueArgs>) {}
    fn on_active(&self, _args: &Gd<CueArgs>) {}
    /// Once a frame while the cue is active.
    fn while_active(&self, _args: &Gd<CueArgs>) {}
    fn on_removed(&self, _args: &Gd<CueArgs>) {}
}

fn tag_of(name: &str) -> Option<TagId> {
    let found = with_world(|world| world.table().find(name));
    match found {
        Ok(Some(tag)) => Some(tag),
        Ok(None) => {
            report(&["GAS_Core: the cue tag '", name, "' is not declared."]);
            None
        }
        Err(error) => {
            report(&["GAS_Core: ", error.reason()]);
            None
        }
    }
}

fn free_all(cues: Vec<Gd<CueNotify>>) {
    for cue in cues {
        if cue.is_instance_valid() {
            cue.free();
        }
    }
}

/// The flags a scene declares in its root, or None, said in the error list,
/// when its root is not a [`CueNotify`].
fn declared(name: &str, scene: &Gd<PackedScene>) -> Option<CueFlags> {
    let Some(raw) = scene.instantiate() else {
        report(&["GAS_Core: the scene of cue '", name, "' cannot be made."]);
        return None;
    };
    let Ok(root) = raw.clone().try_cast::<CueNotify>() else {
        report(&[
            "GAS_Core: the root of the scene of cue '",
            name,
            "' must be a CueNotify.",
        ]);
        let raw = raw;
        raw.free();
        return None;
    };
    let flags = {
        let held = root.bind();
        CueFlags {
            unique_per_instigator: held.unique_per_instigator,
            unique_per_source_object: held.unique_per_source_object,
            allow_multiple_on_active: held.allow_multiple_on_active,
            preallocate: held.preallocate.clamp(0, i64::from(u32::MAX)) as u32,
        }
    };
    root.free();
    Some(flags)
}

/// Play `tag` with the scene. A scene bound again replaces the old one.
pub fn bind_cue(tag: &str, scene: &Gd<PackedScene>) -> bool {
    // What the tables declare is bound first, so what code asks has the last word.
    load_declared();
    bind_scene(tag, scene)
}

fn bind_scene(tag: &str, scene: &Gd<PackedScene>) -> bool {
    let Some(id) = tag_of(tag) else {
        return false;
    };
    let Some(flags) = declared(tag, scene) else {
        return false;
    };
    let name = StringName::from(tag);
    let old = with_stage(|stage| stage.bind(id, name, Presenter::Scene(scene.clone()), flags));
    free_all(old);
    true
}

/// Play `tag` with code.
pub fn bind_handler(tag: &str, flags: CueFlags, handler: Rc<dyn CueHandler>) -> bool {
    load_declared();
    let Some(id) = tag_of(tag) else {
        return false;
    };
    let name = StringName::from(tag);
    let old = with_stage(|stage| stage.bind(id, name, Presenter::Handler(handler), flags));
    free_all(old);
    true
}

pub fn unbind_cue(tag: &str) -> bool {
    load_declared();
    let Some(id) = tag_of(tag) else {
        return false;
    };
    match with_stage(|stage| stage.unbind(id)) {
        Some(old) => {
            free_all(old);
            true
        }
        None => false,
    }
}

/// A cue under `tag` that no handler below it takes plays nothing, even if a
/// handler stands above.
pub fn stop_cues_at(tag: &str) -> bool {
    load_declared();
    let Some(id) = tag_of(tag) else {
        return false;
    };
    with_stage(|stage| stage.catalog.stop(id));
    true
}

/// Make the cues that ask for it ahead of time.
pub fn preallocate_cues() {
    load_declared();
    for (name, scene, wanted) in pool::scenes_to_fill() {
        let mut made = Vec::new();
        for _ in 0..wanted {
            match pool::make(&name, &scene) {
                Some(cue) => {
                    pool::set_state(&cue, false);
                    made.push(cue);
                }
                None => break,
            }
        }
        with_stage(|stage| {
            for cue in made {
                stage.give(&name, cue);
            }
        });
    }
}

/// How many finished cues of `tag` wait to be played again.
pub fn pooled_count(tag: &str) -> usize {
    let Some(id) = tag_of(tag) else {
        return 0;
    };
    with_stage(|stage| stage.binding(id).map_or(0, |binding| binding.pooled.len()))
}

/// Whether a cue of `tag`, or of the handler that takes it, plays on `target`.
pub fn is_cue_active(target: &Gd<Node>, tag: &str) -> bool {
    let Some(id) = tag_of(tag) else {
        return false;
    };
    let matched = with_world(|world| with_stage(|stage| stage.catalog.resolve(world.table(), id)));
    let Ok(Some(matched)) = matched else {
        return false;
    };
    let target = actor(target);
    with_stage(|stage| stage.playbacks.is_running(target, matched))
}

/// Load what the tables declare, now that the game runs, and tell the handlers
/// that their cues are still playing, once a frame.
pub(crate) fn tick(frame: u64) {
    load_declared();
    play::tick(frame);
}

/// Play `tag` once on `target`, with the target as its instigator: what an
/// animation key does.
pub fn fire_cue(target: &Gd<Node>, tag: &str) -> bool {
    if tag.is_empty() || !target.is_instance_valid() {
        return false;
    }
    let Some(id) = tag_of(tag) else {
        return false;
    };
    let entity = find_for_node(target).and_then(|component| component.bind().entity());
    let Some(entity) = entity else {
        return false;
    };
    let params = CueParams::for_target(id, Some(actor(target)), Some(entity), 0.0);
    with_world(|world| world.execute_cue(entity, params)).is_ok_and(|played| played)
}
