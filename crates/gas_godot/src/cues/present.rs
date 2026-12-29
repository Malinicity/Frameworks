//! A notice of the core, read: who receives the cue, if anybody, and what it is told. A cue
//! nobody receives builds nothing and only keeps the books of what plays.

use super::args::CueArgs;
use super::declared::{load_declared, waiting};
use super::notify::CueNotify;
use super::play::{Act, Job, Key};
use super::stage::{Presenter, Running, with_stage};
use crate::host::lend;
use crate::kept::release;
use crate::node_of;
use crate::report::report;
use gas_core::cues::{CueFlags, CueKey};
use gas_core::identity::EntityId;
use gas_core::signals::CueParams;
use gas_core::tags::TagId;
use gas_core::world::{CuePhase, Notice, World};
use godot::prelude::*;

/// Read what the world says about a cue notice, then play it with the world
/// lent to whatever the engine runs meanwhile.
pub(crate) fn present(world: &mut World, entity: EntityId, notice: &Notice) {
    // A cue can come before the first frame: its scene has to be there.
    if matches!(notice, Notice::Cue { .. } | Notice::DirectCue { .. })
        && waiting()
        && let Err(error) = lend(world, load_declared)
    {
        report(&["GAS_Core: ", error.reason()]);
    }
    let Some(job) = prepare(world, entity, notice) else {
        return;
    };
    if let Err(error) = lend(world, || job.run()) {
        report(&["GAS_Core: ", error.reason()]);
    }
}

fn prepare(world: &World, entity: EntityId, notice: &Notice) -> Option<Job> {
    match notice {
        Notice::Cue {
            phase,
            binding,
            spec,
            handle,
            ..
        } => {
            let key = match (phase, handle) {
                (CuePhase::Execute, _) => Key::Once,
                (_, Some(effect)) => Key::Effect(*effect, *binding),
                (_, None) => return None,
            };
            let tag = spec.definition.cues.get(*binding)?.tag;
            // Filled into the value kept for it, whose lists have their room.
            let kept = with_stage(|stage| stage.params.take());
            let mut params = match kept {
                Some(params) => params,
                None => CueParams::new(tag),
            };
            let filled = world.fill_cue_params(entity, spec, *handle, *binding, &mut params);
            let job = filled
                .then(|| decide(world, entity, *phase, key, &params))
                .flatten();
            with_stage(|stage| stage.params = Some(params));
            job
        }
        Notice::DirectCue {
            phase,
            handle,
            params,
        } => {
            let key = handle.map_or(Key::Once, Key::Cue);
            decide(world, entity, *phase, key, params)
        }
        _ => None,
    }
}

/// Where the cue plays, when that node is there.
struct Target(Option<Gd<Node>>);

impl Target {
    fn read(world: &World, params: &CueParams) -> Self {
        let target = params.target;
        Self(target.and_then(|entity| node_of(world.effect_target(entity))))
    }

    /// Whether a scene can be put on it.
    fn takes_a_scene(&self) -> bool {
        self.0.as_ref().is_some_and(|node| node.is_inside_tree())
    }

    /// Whether it has the method it is told with.
    fn listens(&self) -> bool {
        let method = with_stage(|stage| stage.method());
        self.0.as_ref().is_some_and(|node| node.has_method(&method))
    }
}

fn decide(
    world: &World,
    entity: EntityId,
    phase: CuePhase,
    key: Key,
    params: &CueParams,
) -> Option<Job> {
    let matched = with_stage(|stage| stage.catalog.resolve(world.table(), params.tag));
    let subject = if let Some(target) = params.target {
        target
    } else {
        entity
    };
    let playback = CueKey {
        tag: if let Some(tag) = matched {
            tag
        } else {
            params.tag
        },
        target: world.effect_target(subject),
        instigator: params.instigator,
        source_object: params.source_object,
    };
    let presenter = || matched.and_then(|tag| with_stage(|stage| stage.presenter(tag)));
    let act = match phase {
        CuePhase::Execute => {
            let target = Target::read(world, params);
            let presenter = presenter();
            let played = match &presenter {
                Some(Presenter::Handler(_)) => true,
                Some(Presenter::Scene(_)) => target.takes_a_scene(),
                None => false,
            };
            (played || target.listens()).then_some(Act::Execute(presenter))?
        }
        CuePhase::Add => match presenter()? {
            Presenter::Handler(handler) => Act::Handle(handler),
            Presenter::Scene(_) => scene_start(world, params, matched, &playback, key)?,
        },
        CuePhase::Remove => {
            let running = ended(key)?;
            let node = running.node.as_ref();
            let there = node.is_some_and(Gd::is_instance_valid);
            if running.handler.is_none() && !there && !Target::read(world, params).listens() {
                release(running.args);
                return None;
            }
            Act::Remove(running)
        }
    };
    // Taken out of the stage to be asked how many hold each, which calls the engine.
    let mut kept = with_stage(|stage| std::mem::take(&mut stage.args));
    let mut args = kept.take(CueArgs::new_gd);
    with_stage(|stage| stage.args = kept);
    args.bind_mut().write(world, params, matched);
    Some(Job {
        act,
        key,
        matched,
        args,
        playback,
    })
}

/// How a lasting cue of a scene starts: with a new node, or joined to the playback that
/// stands for it, which plays it again only when its flags say so.
fn scene_start(
    world: &World,
    params: &CueParams,
    matched: Option<TagId>,
    playback: &CueKey,
    key: Key,
) -> Option<Act> {
    let target = Target::read(world, params);
    let flags: Option<CueFlags> = matched.and_then(|tag| with_stage(|stage| stage.flags(tag)));
    let standing = flags.filter(|_| target.0.is_some()).and_then(|flags| {
        with_stage(|stage| stage.playbacks.matching(playback, &flags)).map(|id| (id, flags))
    });
    let Some((id, flags)) = standing else {
        return target.takes_a_scene().then_some(Act::Spawn);
    };
    let node = with_stage(|stage| {
        key.stands_for(stage, id);
        stage.playbacks.get_mut(id).and_then(|run| run.node.clone())
    });
    let again: Option<Gd<CueNotify>> = node
        .filter(|_| flags.allow_multiple_on_active)
        .filter(Gd::is_instance_valid);
    again.map(Act::Replay)
}

/// Stop what `key` stands for: its place in the books, and what played it.
fn ended(key: Key) -> Option<Running> {
    with_stage(|stage| {
        let id = match key {
            Key::Once => None,
            Key::Cue(handle) => stage.by_cue.remove(&handle),
            Key::Effect(handle, binding) => stage.by_effect.remove(&(handle, binding)),
        };
        id.and_then(|id| stage.playbacks.end(id))
            .map(|(_, running)| running)
    })
}
