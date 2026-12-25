//! A notice of the core, played: the scene or handler of the cue is told, and
//! the target is told that it was.

use super::args::CueArgs;
use super::notify::CueNotify;
use super::stage::{Presenter, Running, with_stage};
use super::{TARGET_METHOD, event};
use crate::freeing::telling;
use crate::host::lend;
use crate::report::report;
use gas_core::cues::CueKey;
use gas_core::identity::{CueHandle, EffectHandle, EntityId};
use gas_core::signals::CueParams;
use gas_core::tags::TagId;
use gas_core::world::{CuePhase, Notice, World};
use godot::classes::{CanvasItem, Node3D, PackedScene};
use godot::global::Error;
use godot::prelude::*;
use std::rc::Rc;

const ORIGIN: &str = "_gas_origin_scene";

enum Key {
    Once,
    Cue(CueHandle),
    Effect(EffectHandle, usize),
}

struct Job {
    phase: CuePhase,
    key: Key,
    matched: Option<TagId>,
    args: Gd<CueArgs>,
    playback: CueKey,
}

/// Read what the world says about a cue notice, then play it with the world
/// lent to whatever the engine runs meanwhile.
pub(crate) fn present(world: &mut World, entity: EntityId, notice: &Notice) {
    let Some(job) = prepare(world, entity, notice) else {
        return;
    };
    if let Err(error) = lend(world, || job.run()) {
        report(&["GAS_Core: ", error.reason()]);
    }
}

fn prepare(world: &World, entity: EntityId, notice: &Notice) -> Option<Job> {
    let (phase, key, params) = match notice {
        Notice::Cue {
            phase,
            binding,
            spec,
            handle,
            ..
        } => {
            let params = world.cue_params(entity, spec, *handle, *binding)?;
            let key = match (phase, handle) {
                (CuePhase::Execute, _) => Key::Once,
                (_, Some(effect)) => Key::Effect(*effect, *binding),
                (_, None) => return None,
            };
            (*phase, key, Rc::new(params))
        }
        Notice::DirectCue {
            phase,
            handle,
            params,
        } => {
            let key = handle.map_or(Key::Once, Key::Cue);
            (*phase, key, Rc::clone(params))
        }
        _ => return None,
    };
    Some(describe(world, entity, phase, key, &params))
}

fn describe(world: &World, entity: EntityId, phase: CuePhase, key: Key, params: &CueParams) -> Job {
    let matched = with_stage(|stage| stage.catalog.resolve(world.table(), params.tag));
    let subject = if let Some(target) = params.target {
        target
    } else {
        entity
    };
    let target = world.effect_target(subject);
    Job {
        phase,
        key,
        matched,
        args: CueArgs::read(world, params, matched),
        playback: CueKey {
            tag: if let Some(tag) = matched {
                tag
            } else {
                params.tag
            },
            target,
            instigator: params.instigator,
            source_object: params.source_object,
        },
    }
}

impl Job {
    fn run(&self) {
        match self.phase {
            CuePhase::Execute => self.execute(),
            CuePhase::Add => self.activate(),
            CuePhase::Remove => self.deactivate(),
        }
    }

    fn presenter(&self) -> Option<Presenter> {
        let matched = self.matched?;
        with_stage(|stage| stage.presenter(matched))
    }

    /// Tell the target what was played on it, if it wants to know.
    fn told(&self, what: i64) {
        let (target, tag) = {
            let held = self.args.bind();
            (held.target.clone(), held.cue_tag.clone())
        };
        let Some(mut target) = target.filter(Gd::is_instance_valid) else {
            return;
        };
        if target.has_method(TARGET_METHOD) {
            let said = [tag.to_variant(), what.to_variant(), self.args.to_variant()];
            let _ = target.call(TARGET_METHOD, &said);
        }
    }

    /// The node of the cue's scene, under the target.
    fn parented(&self) -> Option<Gd<CueNotify>> {
        let matched = self.matched?;
        let target = self.args.bind().target.clone();
        let mut target = target.filter(|node| node.is_instance_valid() && node.is_inside_tree())?;
        let cue = acquire(matched)?;
        let node = cue.clone().upcast::<Node>();
        if let Some(mut previous) = node.get_parent() {
            previous.remove_child(&node);
        }
        target.add_child(&node);
        Some(cue)
    }

    fn execute(&self) {
        match self.presenter() {
            Some(Presenter::Handler(handler)) => handler.on_execute(&self.args),
            Some(Presenter::Scene(_)) => {
                if let Some(mut cue) = self.parented() {
                    cue.bind_mut().execute_cue(self.args.clone());
                }
            }
            None => {}
        }
        self.told(event::EXECUTED);
    }

    fn begin(
        &self,
        node: Option<Gd<CueNotify>>,
        handler: Option<Rc<dyn super::CueHandler>>,
    ) -> u64 {
        let running = Running {
            node,
            handler,
            args: self.args.clone(),
        };
        with_stage(|stage| {
            let id = stage.playbacks.begin(self.playback, running);
            match self.key {
                Key::Once => {}
                Key::Cue(handle) => {
                    stage.by_cue.insert(handle, id);
                }
                Key::Effect(handle, binding) => {
                    stage.by_effect.insert((handle, binding), id);
                }
            }
            id
        })
    }

    /// Stand for a playback that is already running.
    fn join(&self, id: u64) {
        with_stage(|stage| match self.key {
            Key::Once => {}
            Key::Cue(handle) => {
                stage.by_cue.insert(handle, id);
            }
            Key::Effect(handle, binding) => {
                stage.by_effect.insert((handle, binding), id);
            }
        });
    }

    fn activate(&self) {
        match self.presenter() {
            Some(Presenter::Handler(handler)) => {
                self.begin(None, Some(Rc::clone(&handler)));
                handler.on_active(&self.args);
                self.told(event::ON_ACTIVE);
            }
            Some(Presenter::Scene(_)) => self.activate_scene(),
            None => {}
        }
    }

    fn activate_scene(&self) {
        let valid = self
            .args
            .bind()
            .target
            .as_ref()
            .is_some_and(Gd::is_instance_valid);
        let flags = self
            .matched
            .and_then(|tag| with_stage(|stage| stage.flags(tag)));
        let standing = flags
            .filter(|_| valid)
            .and_then(|flags| with_stage(|stage| stage.playbacks.matching(&self.playback, &flags)));
        if let (Some(id), Some(flags)) = (standing, flags) {
            self.join(id);
            let node =
                with_stage(|stage| stage.playbacks.get_mut(id).and_then(|run| run.node.clone()));
            if let Some(mut node) = node.filter(|_| flags.allow_multiple_on_active) {
                node.bind_mut().begin_persistent(self.args.clone());
                self.told(event::ON_ACTIVE);
            }
            return;
        }
        let Some(mut cue) = self.parented() else {
            return;
        };
        self.begin(Some(cue.clone()), None);
        cue.bind_mut().begin_persistent(self.args.clone());
        self.told(event::ON_ACTIVE);
    }

    fn deactivate(&self) {
        let ended = with_stage(|stage| {
            let id = match self.key {
                Key::Once => None,
                Key::Cue(handle) => stage.by_cue.remove(&handle),
                Key::Effect(handle, binding) => stage.by_effect.remove(&(handle, binding)),
            };
            id.and_then(|id| stage.playbacks.end(id))
        });
        let Some((_, running)) = ended else {
            return;
        };
        self.told(event::REMOVED);
        if let Some(handler) = running.handler {
            handler.on_removed(&self.args);
            return;
        }
        // A cue that left with its target is over.
        let node = running.node.filter(Gd::is_instance_valid);
        if let Some(mut node) = node.filter(|node| !node.is_queued_for_deletion()) {
            node.bind_mut().end_persistent(self.args.clone());
        }
    }
}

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
    cue.bind_mut().gameplay_cue_tag = name.clone();
    cue.set_meta(ORIGIN, &scene.to_variant());
    let finished = Callable::from_fn("cue_finished", |said| {
        let cue = said
            .first()
            .and_then(|held| held.try_to::<Gd<CueNotify>>().ok());
        let tag = said
            .get(1)
            .and_then(|held| held.try_to::<StringName>().ok());
        if let (Some(cue), Some(tag)) = (cue, tag) {
            finished(&cue, &tag);
        }
    });
    if cue.connect("cue_finished", &finished) != Error::OK {
        report(&["GAS_Core: a cue could not be told to say when it is over."]);
    }
    Some(cue)
}

fn acquire(tag: TagId) -> Option<Gd<CueNotify>> {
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

/// A cue that is over goes back to wait, or goes for good when its scene was
/// replaced meanwhile.
fn finished(cue: &Gd<CueNotify>, tag: &StringName) {
    with_stage(|stage| {
        stage
            .playbacks
            .end_where(|running| running.node.as_ref() == Some(cue));
    });
    let origin = cue
        .has_meta(ORIGIN)
        .then(|| cue.get_meta(ORIGIN).try_to::<Gd<PackedScene>>().ok())
        .flatten();
    let current = with_stage(|stage| {
        stage
            .binding_named(tag)
            .and_then(|binding| match &binding.presenter {
                Presenter::Scene(scene) => Some(scene.clone()),
                Presenter::Handler(_) => None,
            })
    });
    let node = cue.clone().upcast::<Node>();
    if origin.is_none() || origin != current {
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

pub(super) fn tick(frame: u64) {
    let handlers = with_stage(|stage| {
        if stage.ticked == frame {
            return Vec::new();
        }
        stage.ticked = frame;
        stage
            .playbacks
            .values_mut()
            .filter_map(|running| Some((running.handler.clone()?, running.args.clone())))
            .collect::<Vec<_>>()
    });
    // Outside the world's work: the handlers are code of the game all the same.
    for (handler, args) in handlers {
        telling(|| handler.while_active(&args));
    }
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
