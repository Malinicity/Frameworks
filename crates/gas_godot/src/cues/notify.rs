//! The root of a cue's scene. It plays what it is given for as long as the cue
//! lasts and says when it is over. By default its hooks play the effect sets;
//! a child of the node may take the place of each, see [`super::HOOKS_NODE`],
//! and ask for what the hook does by default with its `default_` method.

use super::args::CueArgs;
use super::effects::CueEffectSet;
use super::hooks::{Hook, Hooks};
use super::spawn::Spawned;
use crate::freeing::{put_off, take_out, telling};
use godot::classes::notify::NodeNotification;
use godot::classes::{INode, SceneTreeTimer};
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
        let elapsed = Callable::from_object_method(&self.to_gd(), "auto_destroy_elapsed");
        timer.connect(
            "timeout",
            &elapsed.bind(&[(self.playback as i64).to_variant()]),
        );
    }

    #[func]
    fn auto_destroy_elapsed(&mut self, scheduled: i64) {
        if scheduled as u64 == self.playback {
            self.finish_cue();
        }
    }

    #[func]
    pub fn finish_cue(&mut self) {
        self.spawned.clear();
        self.current = None;
        let (me, tag) = (self.to_gd(), self.gameplay_cue_tag.clone());
        telling(|| {
            self.base_mut()
                .emit_signal("cue_finished", &[me.to_variant(), tag.to_variant()]);
        });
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
        self.hand_over(0);
    }

    /// The removal set only: taking away is `on_removed`'s alone.
    #[func]
    pub fn default_on_removed(&mut self, params: Gd<CueArgs>) {
        let removal = self.on_removal.clone();
        self.play_default([removal], &params);
    }

    /// Whether a playback of this node is still the one that began last.
    pub(super) fn begin_playback(&mut self, params: &Gd<CueArgs>) {
        self.current = Some(params.clone());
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
            self.hand_over(first);
        }
    }
}

#[godot_api]
impl INode for CueNotify {
    fn ready(&mut self) {
        self.base_mut().set_process(false);
    }

    /// A cue that goes with its target while code runs is not lost under it:
    /// neither it nor the child with its hooks.
    fn on_notification(&mut self, what: NodeNotification) {
        if what != NodeNotification::PREDELETE {
            return;
        }
        let parent = self.base().get_parent();
        if parent.is_some_and(|parent| parent.get_parent().is_none()) {
            take_out(&mut self.base_mut());
            put_off(self.to_gd().upcast());
        }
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
