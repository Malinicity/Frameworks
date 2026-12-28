//! A cue somebody receives, played: its scene or handler is told, and the target is told that
//! it was. The world is lent meanwhile.

use super::args::CueArgs;
use super::notify::CueNotify;
use super::pool::acquire;
use super::stage::{Presenter, Running, Stage, with_stage};
use super::{CueHandler, event};
use crate::kept::release;
use gas_core::cues::CueKey;
use gas_core::identity::{CueHandle, EffectHandle};
use gas_core::tags::TagId;
use godot::prelude::*;
use std::rc::Rc;

/// What a cue is known by to whoever removes it.
#[derive(Clone, Copy)]
pub(super) enum Key {
    Once,
    Cue(CueHandle),
    Effect(EffectHandle, usize),
}

impl Key {
    /// Let this cue stand for the playback `id`.
    pub(super) fn stands_for(self, stage: &mut Stage, id: u64) {
        match self {
            Self::Once => {}
            Self::Cue(handle) => {
                stage.by_cue.insert(handle, id);
            }
            Self::Effect(handle, binding) => {
                stage.by_effect.insert((handle, binding), id);
            }
        }
    }
}

pub(super) enum Act {
    /// A cue played once, by its scene or handler when it has one.
    Execute(Option<Presenter>),
    /// A lasting cue its handler starts.
    Handle(Rc<dyn CueHandler>),
    /// A lasting cue its scene starts with a node of its own.
    Spawn,
    /// A lasting cue the node already playing plays again.
    Replay(Gd<CueNotify>),
    /// A cue that is over, with what played it.
    Remove(Running),
}

pub(super) struct Job {
    pub act: Act,
    pub key: Key,
    pub matched: Option<TagId>,
    pub args: Gd<CueArgs>,
    pub playback: CueKey,
}

impl Job {
    pub(super) fn run(self) {
        let Self {
            act,
            key,
            matched,
            args,
            playback,
        } = self;
        let cue = Told { matched, args };
        match act {
            Act::Execute(presenter) => cue.execute(presenter),
            Act::Handle(handler) => {
                cue.begin(key, playback, None, Some(Rc::clone(&handler)));
                handler.on_active(&cue.args);
                cue.tell(event::ON_ACTIVE);
            }
            Act::Spawn => {
                if let Some(mut node) = cue.parented() {
                    cue.begin(key, playback, Some(node.clone()), None);
                    node.bind_mut().begin_persistent(cue.args.clone());
                    cue.tell(event::ON_ACTIVE);
                }
            }
            Act::Replay(mut node) => {
                node.bind_mut().begin_persistent(cue.args.clone());
                cue.tell(event::ON_ACTIVE);
            }
            Act::Remove(running) => cue.remove(running),
        }
        release(cue.args);
    }
}

/// The value of one cue, as it is handed round.
struct Told {
    matched: Option<TagId>,
    args: Gd<CueArgs>,
}

impl Told {
    /// Tell the target what was played on it, if it wants to know.
    fn tell(&self, what: i64) {
        let (target, tag) = {
            let held = self.args.bind();
            (held.living_target(), held.cue_tag.clone())
        };
        let Some(mut target) = target else {
            return;
        };
        let method = with_stage(|stage| stage.method());
        if !target.has_method(&method) {
            return;
        }
        // Kept from one call to the next; a call inside this one takes another.
        let kept = with_stage(|stage| stage.lists.pop());
        let mut said = if let Some(said) = kept {
            said
        } else {
            let mut three = VarArray::new();
            three.resize(3, &Variant::nil());
            three
        };
        said.set(0, &tag.to_variant());
        said.set(1, &what.to_variant());
        said.set(2, &self.args.to_variant());
        target.callv(&method, &said);
        // Nothing of the cue is kept alive between calls.
        for at in 0..said.len() {
            said.set(at, &Variant::nil());
        }
        with_stage(|stage| stage.lists.push(said));
    }

    /// The node of the cue's scene, under the target.
    fn parented(&self) -> Option<Gd<CueNotify>> {
        let matched = self.matched?;
        let target = self.args.bind().living_target();
        let mut target = target.filter(|node| node.is_inside_tree())?;
        let cue = acquire(matched)?;
        let node = cue.clone().upcast::<Node>();
        if let Some(mut previous) = node.get_parent() {
            previous.remove_child(&node);
        }
        target.add_child(&node);
        Some(cue)
    }

    fn execute(&self, presenter: Option<Presenter>) {
        match presenter {
            Some(Presenter::Handler(handler)) => handler.on_execute(&self.args),
            Some(Presenter::Scene(_)) => {
                if let Some(mut cue) = self.parented() {
                    cue.bind_mut().execute_cue(self.args.clone());
                }
            }
            None => {}
        }
        self.tell(event::EXECUTED);
    }

    fn begin(
        &self,
        key: Key,
        playback: CueKey,
        node: Option<Gd<CueNotify>>,
        handler: Option<Rc<dyn CueHandler>>,
    ) {
        let running = Running {
            node,
            handler,
            args: self.args.clone(),
        };
        with_stage(|stage| {
            let id = stage.playbacks.begin(playback, running);
            key.stands_for(stage, id);
        });
    }

    fn remove(&self, running: Running) {
        let Running {
            node,
            handler,
            args,
        } = running;
        release(args);
        self.tell(event::REMOVED);
        if let Some(handler) = handler {
            handler.on_removed(&self.args);
            return;
        }
        // A cue that left with its target is over.
        let node = node.filter(Gd::is_instance_valid);
        if let Some(mut node) = node.filter(|node| !node.is_queued_for_deletion()) {
            node.bind_mut().end_persistent(self.args.clone());
        }
    }
}

/// Tell the handlers of the cues that are playing, once a frame.
pub(super) fn tick(frame: u64) {
    let due = with_stage(|stage| {
        if stage.ticked == frame {
            return None;
        }
        stage.ticked = frame;
        // Listed first, so that a handler may start and stop cues while it is told.
        let mut due = std::mem::take(&mut stage.due);
        let running = stage.playbacks.values_mut();
        due.extend(
            running.filter_map(|running| Some((running.handler.clone()?, running.args.clone()))),
        );
        Some(due)
    });
    let Some(mut due) = due else {
        return;
    };
    for (handler, args) in due.drain(..) {
        handler.while_active(&args);
        release(args);
    }
    with_stage(|stage| stage.due = due);
}
