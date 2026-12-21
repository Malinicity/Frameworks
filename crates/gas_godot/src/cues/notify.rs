//! The root of a cue's scene. It plays what it is given for as long as the cue
//! lasts and says when it is over. The hooks are virtual: a script may
//! override them, and by default they play the effect sets.

use super::args::CueArgs;
use super::effects::CueEffectSet;
use super::spawn::Spawned;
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
        self.base_mut()
            .emit_signal("cue_finished", &[me.to_variant(), tag.to_variant()]);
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

    #[func(virtual)]
    pub fn executed(&mut self, params: Gd<CueArgs>) {
        self.play_cue(params);
    }

    /// What a one-shot cue does: play its burst.
    #[func(virtual)]
    pub fn play_cue(&mut self, params: Gd<CueArgs>) {
        let burst = self.burst.clone();
        self.play_set(burst, &params);
    }

    #[func(virtual)]
    pub fn on_active(&mut self, params: Gd<CueArgs>) {
        let (applied, looping) = (self.on_application.clone(), self.looping.clone());
        self.play_set(applied, &params);
        self.play_set(looping, &params);
        self.since_recurred = 0.0;
        let recurs = self.recurring.is_some() && self.recurring_interval > 0.0;
        self.base_mut().set_process(recurs);
    }

    #[func(virtual)]
    pub fn while_active(&mut self, _params: Gd<CueArgs>) {}

    #[func(virtual)]
    pub fn on_removed(&mut self, params: Gd<CueArgs>) {
        self.base_mut().set_process(false);
        self.spawned.clear();
        let removal = self.on_removal.clone();
        self.play_set(removal, &params);
        let node = self.to_gd().upcast::<Node>();
        self.spawned.release(&node, self.destroy_delay);
    }

    /// Whether a playback of this node is still the one that began last.
    pub(super) fn begin_playback(&mut self, params: &Gd<CueArgs>) {
        self.current = Some(params.clone());
        self.playback += 1;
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
