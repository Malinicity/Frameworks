//! What an ability does, and what it is given to do it with.

use super::{GroupMode, Task, TaskError, Wait, WaitProgress, Wake};
use crate::identity::CueHandle;
use crate::identity::{AbilityHandle, ActivationId, EntityId, TaskId};
use crate::signals::CueParams;
use crate::signals::{Actor, EffectContext, EventData};
use crate::tags::TagId;
use crate::world::{CommitResult, World};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// The activation is done; `auto_end_on_activate_return` applies.
    Returned,
    /// It goes on until it is ended or woken.
    Waiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelReason {
    None,
    Ended,
    Aborted,
    Removed,
    Cleanup,
    CancelledByTag,
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemovalPolicy {
    /// Cancel what runs and take the ability away now.
    #[default]
    CancelImmediately,
    /// Take no new activation and leave once nothing runs.
    AfterActiveEnd,
}

/// What started an activation.
#[derive(Clone, Debug, Default)]
pub struct ActivationContext {
    pub effect: Option<EffectContext>,
    pub event: Option<Rc<EventData>>,
}

impl ActivationContext {
    pub fn from_event(event: EventData) -> Self {
        Self::from_shared(Rc::new(event))
    }

    pub(crate) fn from_shared(event: Rc<EventData>) -> Self {
        Self {
            effect: event.context,
            event: Some(event),
        }
    }
}

/// The methods of one instance. They take `&self` because the world may call
/// back into an instance that is already running; state that changes lives in
/// cells.
pub trait Ability {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow;

    /// One of the run's tasks has something to say. `Returned` ends the
    /// activation as it does from `activate`.
    fn resume(&self, _cx: &mut AbilityCx<'_>, _wake: Wake) -> Flow {
        Flow::Returned
    }

    fn input_pressed(&self, cx: &mut AbilityCx<'_>) {
        cx.default_input_pressed();
    }

    /// A press while running.
    fn active_input_pressed(&self, _cx: &mut AbilityCx<'_>) {}

    fn input_released(&self, cx: &mut AbilityCx<'_>) {
        cx.default_input_released();
    }

    fn active_input_released(&self, _cx: &mut AbilityCx<'_>) {}

    fn ended(&self, _cx: &mut AbilityCx<'_>, _cancelled: bool) {}

    fn granted(&self, _cx: &mut AbilityCx<'_>) {}

    fn removed(&self, _cx: &mut AbilityCx<'_>) {}

    fn avatar_changed(&self, _cx: &mut AbilityCx<'_>, _old: Option<Actor>, _new: Option<Actor>) {}

    fn should_respond_to_event(&self, _event: &EventData) -> bool {
        true
    }

    fn can_be_cancelled(&self) -> bool {
        true
    }

    /// Become fresh again before a pooled instance is reused.
    fn renew(&mut self) {}

    /// True when the ability keeps nothing of a grant or of a run in itself. The world then
    /// builds one instance for the definition, and every grant of it shares that one, so
    /// that granting it again builds nothing. `renew` is not called on it.
    fn is_stateless(&self) -> bool {
        false
    }

    /// What a running instance holds that a load cannot work out, such as which step it is at
    /// and how far its waits have come (`World::wait_progress`). `None`, the default, says its
    /// runs cannot be resumed, and `World::save` refuses while one is going.
    fn save_run(&self, _world: &World) -> Option<Vec<u8>> {
        None
    }

    /// Take back what `save_run` wrote, into a fresh instance and before the entity is touched.
    /// False refuses the record. `granted` is called after it.
    fn load_run(&self, _state: &[u8]) -> bool {
        false
    }

    /// A run came back from a record. Neither `activate` nor `commit` was called for it: arm its
    /// waits again with `AbilityCx::resume_wait` and find its cues with `AbilityCx::cues`.
    fn restored(&self, _cx: &mut AbilityCx<'_>) {}
}

/// One call into an instance.
pub struct AbilityCx<'a> {
    pub world: &'a mut World,
    pub(crate) handle: AbilityHandle,
    pub(crate) activation: Option<ActivationId>,
    pub(crate) level: f64,
    pub(crate) context: ActivationContext,
    pub(crate) instance: Rc<dyn Ability>,
}

impl AbilityCx<'_> {
    pub fn handle(&self) -> AbilityHandle {
        self.handle
    }

    pub fn entity(&self) -> EntityId {
        self.handle.entity()
    }

    /// The run this call is about; none outside an activation.
    pub fn activation(&self) -> Option<ActivationId> {
        self.activation
    }

    pub fn level(&self) -> f64 {
        self.level
    }

    pub fn event(&self) -> Option<&EventData> {
        self.context.event.as_deref()
    }

    pub fn effect_context(&self) -> Option<EffectContext> {
        self.context.effect
    }

    /// Whether the run this call is about is still going.
    pub fn is_current(&self) -> bool {
        self.activation
            .is_some_and(|activation| self.world.is_activation_current(self.handle, activation))
    }

    /// End this run. False if it had already ended.
    pub fn end(&mut self, cancelled: bool) -> bool {
        let Some(activation) = self.activation else {
            return false;
        };
        self.world
            .finish(self.handle, activation, cancelled, CancelReason::Ended)
    }

    /// Whether other abilities may cancel this run.
    pub fn set_cancelable(&mut self, cancelable: bool) {
        if let Some(activation) = self.activation {
            self.world
                .set_cancelable(self.handle, activation, cancelable);
        }
    }

    /// Pay the costs and start the cooldown of this run.
    pub fn commit(&mut self) -> Rc<CommitResult> {
        let index = self.world.instance_of(self.handle, &self.instance);
        match index {
            Some(index) => self.world.commit_instance(self.handle, index),
            None => self.world.commit_ability(self.handle),
        }
    }

    /// Wake this run when `wait` is answered.
    pub fn wait(&mut self, wait: Wait) -> Result<TaskId, TaskError> {
        let index = self.index()?;
        self.world
            .start_wait(self.handle, index, self.activation, wait)
    }

    /// Wait again for what a restored run had been waiting for, already `progress` along.
    pub fn resume_wait(&mut self, wait: Wait, progress: WaitProgress) -> Result<TaskId, TaskError> {
        let index = self.index()?;
        self.world
            .resume_wait(self.handle, index, self.activation, wait, progress)
    }

    /// Run a task of the game's own.
    pub fn run(&mut self, task: Rc<dyn Task>) -> Result<TaskId, TaskError> {
        let index = self.index()?;
        self.world
            .start_custom(self.handle, index, self.activation, task)
    }

    /// Wait for several tasks as one.
    pub fn group(&mut self, mode: GroupMode, members: &[TaskId]) -> Result<TaskId, TaskError> {
        let index = self.index()?;
        self.world
            .start_group(self.handle, index, self.activation, mode, members)
    }

    fn index(&self) -> Result<usize, TaskError> {
        self.world
            .instance_of(self.handle, &self.instance)
            .ok_or(TaskError::Ended)
    }

    fn own_cue(&self, tag: TagId) -> CueParams {
        let entity = self.handle.entity();
        CueParams::for_target(
            tag,
            Some(self.world.effect_target(entity)),
            Some(entity),
            0.0,
        )
    }

    /// Play a cue once on the owner.
    pub fn execute_cue(&mut self, tag: TagId) -> bool {
        let params = self.own_cue(tag);
        self.world.execute_cue(self.handle.entity(), params)
    }

    /// Start a cue that stops with this run at the latest.
    pub fn add_cue(&mut self, tag: TagId) -> Option<CueHandle> {
        let params = self.own_cue(tag);
        self.add_cue_with(params)
    }

    pub fn add_cue_with(&mut self, params: CueParams) -> Option<CueHandle> {
        let run = self.activation.filter(|_| self.is_current())?;
        let started = Some((self.handle, run));
        self.world.start_cue(self.handle.entity(), params, started)
    }

    /// The cues this run started that still play, the oldest first, each with the handle that
    /// removes it.
    pub fn cues(&self) -> impl Iterator<Item = (CueHandle, &CueParams)> {
        self.activation
            .into_iter()
            .flat_map(|run| self.world.run_cues(self.handle, run))
    }

    /// Stop a cue this run started.
    pub fn remove_cue(&mut self, handle: CueHandle) -> bool {
        self.activation
            .is_some_and(|run| self.world.remove_run_cue(self.handle, run, handle))
    }

    /// Take the ability away from its owner.
    pub fn remove(&mut self) -> bool {
        self.world
            .remove_ability(self.handle, RemovalPolicy::CancelImmediately)
            .is_ok()
    }

    /// A press starts the ability, or reaches the run that is going.
    pub fn default_input_pressed(&mut self) {
        let instance = Rc::clone(&self.instance);
        if self.world.is_running(self.handle, &instance) {
            instance.active_input_pressed(self);
        } else {
            // The refusal is announced to the listeners; a press says no more.
            let _refused = self
                .world
                .try_activate(self.handle, ActivationContext::default());
        }
    }

    pub fn default_input_released(&mut self) {
        let instance = Rc::clone(&self.instance);
        if !self.world.is_running(self.handle, &instance) {
            return;
        }
        if self.world.ends_on_release(self.handle) {
            self.world.end_ability(self.handle, true);
        } else {
            instance.active_input_released(self);
        }
    }
}
