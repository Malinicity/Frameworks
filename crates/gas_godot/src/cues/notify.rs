//! The root of a cue's scene. It plays what it is given for as long as the cue
//! lasts and says when it is over. By default its hooks play the effect sets;
//! a child of the node may take the place of each, see [`super::HOOKS_NODE`],
//! and ask for what the hook does by default with its `default_` method.

use super::args::CueArgs;
use super::effects::CueEffectSet;
use super::hooks::{Hook, Hooks};
use super::pool::finished;
use super::spawn::Spawned;
use crate::kept::release;
use godot::classes::{INode, PackedScene, SceneTreeTimer};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct CueNotify {
    pub(super) base: Base<Node>,
    #[export]
    #[init(val = true)]
    pub auto_destroy: bool,
    #[export(range = (0.0, 600.0, 0.05, or_greater))]
    #[init(val = 2.0)]
    pub destroy_delay: f64,
    #[export]
    pub unique_per_instigator: bool,
    #[export]
    pub unique_per_source_object: bool,
    #[export]
    #[init(val = true)]
    pub allow_multiple_on_active: bool,
    #[export(range = (0.0, 64.0, 1.0, or_greater))]
    pub preallocate: i64,
    /// Played once when the cue is executed.
    #[export]
    pub burst: Option<Gd<CueEffectSet>>,
    /// Played when a lasting cue starts.
    #[export]
    pub on_application: Option<Gd<CueEffectSet>>,
    /// Played with `on_application` and kept until the cue is removed.
    #[export]
    pub looping: Option<Gd<CueEffectSet>>,
    /// Played again every `recurring_interval` seconds while the cue lasts.
    #[export]
    pub recurring: Option<Gd<CueEffectSet>>,
    #[export]
    pub on_removal: Option<Gd<CueEffectSet>>,
    #[export(range = (0.0, 60.0, 0.05, or_greater))]
    #[init(val = 1.0)]
    pub recurring_interval: f64,
    #[var]
    pub gameplay_cue_tag: StringName,
    /// The scene the pool made it from; none for a node the game made itself.
    pub(super) origin: Option<Gd<PackedScene>>,
    /// The call of its destroy delay, made once: each delay binds its playback to it.
    elapsed: Option<Callable>,
    pub(super) current: Option<Gd<CueArgs>>,
    playback: u64,
    since_recurred: f64,
    pub(super) spawned: Spawned,
    pub(super) hooks: Hooks,
}

#[godot_api]
impl CueNotify {
    /// Said when the cue is over, for whoever pools it.
    #[signal]
    pub fn cue_finished(cue_node: Gd<CueNotify>, tag: StringName);
    #[signal]
    pub fn camera_shake_requested(shake: StringName, params: Gd<CueArgs>);
    #[signal]
    pub fn haptics_requested(haptics: StringName, params: Gd<CueArgs>);

    #[func]
    pub fn execute_cue(&mut self, params: Gd<CueArgs>) {
        self.begin_playback(&params);
        self.executed(params);
        if !self.auto_destroy {
            return;
        }
        if !self.base().is_inside_tree() {
            crate::report::report(&[
                "GAS_Core: cue '",
                &self.gameplay_cue_tag.to_string(),
                "' played outside the scene tree; it will not auto-destroy.",
            ]);
            return;
        }
        let mut tree = self.base().get_tree();
        let mut timer: Gd<SceneTreeTimer> = tree.create_timer(self.destroy_delay);
        let elapsed = self.after_delay();
        timer.connect(&self.hooks.names.timeout, &elapsed);
    }

    /// The call a destroy delay of the playback that is going makes.
    fn after_delay(&mut self) -> Callable {
        let cue = self.to_gd();
        // Linked to the node, so a cue freed first is never called; not a
        // method of the class, so no graph is offered it.
        let elapsed = self.elapsed.get_or_insert_with(|| {
            let mut told = cue.clone();
            Callable::from_linked_fn("auto_destroy_elapsed", &cue, move |bound| {
                let scheduled = bound.first().and_then(|held| held.try_to::<i64>().ok());
                if let Some(scheduled) = scheduled {
                    let mut cue = told.bind_mut();
                    cue.auto_destroy_elapsed(scheduled.cast_unsigned());
                }
            })
        });
        let elapsed = elapsed.clone();
        let playback = self.playback.cast_signed().to_variant();
        self.hooks.bound.set(0, &playback);
        elapsed.bindv(&self.hooks.bound)
    }

    fn auto_destroy_elapsed(&mut self, scheduled: u64) {
        if scheduled == self.playback {
            self.finish_cue();
        }
    }

    #[func]
    pub fn finish_cue(&mut self) {
        self.spawned.clear();
        let current = self.current.take();
        let (me, tag) = (self.to_gd(), self.gameplay_cue_tag.clone());
        // Kept for the next time before whoever else listens is told.
        if let Some(origin) = self.origin.clone() {
            let _released = self.base_mut();
            finished(&me, &tag, &origin);
        }
        // Once its playback has let go of it too.
        if let Some(current) = current {
            release(current);
        }
        let signal = self.hooks.names.cue_finished.clone();
        if self.base().has_connections(&signal) {
            self.base_mut()
                .emit_signal(&signal, &[me.to_variant(), tag.to_variant()]);
        }
    }

    #[func]
    pub fn begin_persistent(&mut self, params: Gd<CueArgs>) {
        self.begin_playback(&params);
        self.on_active(params.clone());
        self.while_active(params);
    }

    #[func]
    pub fn end_persistent(&mut self, params: Gd<CueArgs>) {
        self.on_removed(params);
        self.finish_cue();
    }

    #[func]
    pub fn executed(&mut self, params: Gd<CueArgs>) {
        if !self.delegated(Hook::Executed, &params) {
            self.default_executed(params);
        }
    }

    #[func]
    pub fn default_executed(&mut self, params: Gd<CueArgs>) {
        self.play_cue(params);
    }

    /// What a one-shot cue does: play its burst.
    #[func]
    pub fn play_cue(&mut self, params: Gd<CueArgs>) {
        if !self.delegated(Hook::PlayCue, &params) {
            self.default_play_cue(params);
        }
    }

    #[func]
    pub fn default_play_cue(&mut self, params: Gd<CueArgs>) {
        let burst = self.burst.clone();
        self.play_default([burst], &params);
    }

    #[func]
    pub fn on_active(&mut self, params: Gd<CueArgs>) {
        if !self.delegated(Hook::OnActive, &params) {
            self.default_on_active(params);
        }
    }

    #[func]
    pub fn default_on_active(&mut self, params: Gd<CueArgs>) {
        let sets = [self.on_application.clone(), self.looping.clone()];
        self.play_default(sets, &params);
        self.since_recurred = 0.0;
        let recurs = self.recurring.is_some() && self.recurring_interval > 0.0;
        self.base_mut().set_process(recurs);
    }

    #[func]
    pub fn while_active(&mut self, params: Gd<CueArgs>) {
        if !self.delegated(Hook::WhileActive, &params) {
            self.default_while_active(params);
        }
    }

    /// It does nothing; it is here so that every hook has its default.
    #[func]
    pub fn default_while_active(&mut self, _params: Gd<CueArgs>) {}

    /// What it plays can be replaced; what it takes away cannot.
    #[func]
    pub fn on_removed(&mut self, params: Gd<CueArgs>) {
        // Asked for from the method that replaces it: the call around that one
        // takes away what the cue keeps.
        if self.hooks.is_running(Hook::Removed) {
            self.default_on_removed(params);
            return;
        }
        self.base_mut().set_process(false);
        self.spawned.clear();
        if !self.delegated(Hook::Removed, &params) {
            self.default_on_removed(params);
        }
        let node = self.to_gd().upcast::<Node>();
        let delay = self.destroy_delay;
        self.spawned.release(0, &node, delay, &self.hooks.names);
    }

    /// The removal set only: taking away is `on_removed`'s alone.
    #[func]
    pub fn default_on_removed(&mut self, params: Gd<CueArgs>) {
        let removal = self.on_removal.clone();
        self.play_default([removal], &params);
    }

    /// Whether a playback of this node is still the one that began last.
    pub(super) fn begin_playback(&mut self, params: &Gd<CueArgs>) {
        if let Some(earlier) = self.current.replace(params.clone()) {
            release(earlier);
        }
        self.playback += 1;
    }
}

impl CueNotify {
    /// Play what a default plays. Once the playback is over nothing is left to
    /// take it away, so it is let go after the destroy delay.
    fn play_default<const N: usize>(
        &mut self,
        sets: [Option<Gd<CueEffectSet>>; N],
        params: &Gd<CueArgs>,
    ) {
        let first = self.spawned.held();
        for set in sets {
            self.play_set(set, params);
        }
        if self.playback > 0 && self.current.is_none() {
            let node = self.to_gd().upcast::<Node>();
            let delay = self.destroy_delay;
            self.spawned.release(first, &node, delay, &self.hooks.names);
        }
    }
}

#[godot_api]
impl INode for CueNotify {
    fn ready(&mut self) {
        self.base_mut().set_process(false);
    }

    fn process(&mut self, delta: f64) {
        let Some(current) = self.current.clone() else {
            return;
        };
        self.since_recurred += delta;
        if self.since_recurred < self.recurring_interval {
            return;
        }
        self.since_recurred = 0.0;
        let recurring = self.recurring.clone();
        self.play_set(recurring, &current);
    }
}
