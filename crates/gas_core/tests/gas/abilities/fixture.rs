//! An ability that writes down what it is told, and can be told to act.

use crate::world::fixture::{Fail, Rig, rig_with};
use gas_core::effects::Actor;
use gas_core::identity::{AbilityHandle, ActivationId, EntityId};
use gas_core::signals::EventData;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, Flow, GrantOptions, Limits, Listener,
    Notice, World,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Granted,
    Activated,
    Ended(bool),
    Removed,
    Pressed,
    ActivePressed,
    Released,
    ActiveReleased,
    AvatarChanged,
}

/// What the abilities of one definition were told, in order, and how they are
/// to behave.
#[derive(Default)]
pub struct Script {
    pub steps: RefCell<Vec<Step>>,
    /// Stay active after `activate`.
    pub waits: Cell<bool>,
    pub refuses_cancel: Cell<bool>,
    pub ignores_events: Cell<bool>,
    /// Remove the grant from inside `activate`.
    pub removes_itself: Cell<bool>,
    /// How many times each instance has run since it was renewed.
    pub runs_seen: RefCell<Vec<u32>>,
    pub built: Cell<u32>,
}

impl Script {
    pub fn waiting() -> Rc<Self> {
        let script = Self::default();
        script.waits.set(true);
        Rc::new(script)
    }

    pub fn told(&self, step: Step) -> usize {
        self.steps
            .borrow()
            .iter()
            .filter(|held| **held == step)
            .count()
    }

    fn note(&self, step: Step) {
        self.steps.borrow_mut().push(step);
    }
}

struct Scripted {
    script: Rc<Script>,
    runs: Cell<u32>,
}

impl Ability for Scripted {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        self.script.note(Step::Activated);
        self.runs.set(self.runs.get() + 1);
        self.script.runs_seen.borrow_mut().push(self.runs.get());
        if self.script.removes_itself.get() {
            cx.remove();
        }
        if self.script.waits.get() {
            Flow::Waiting
        } else {
            Flow::Returned
        }
    }

    fn input_pressed(&self, cx: &mut AbilityCx<'_>) {
        self.script.note(Step::Pressed);
        cx.default_input_pressed();
    }

    fn active_input_pressed(&self, _: &mut AbilityCx<'_>) {
        self.script.note(Step::ActivePressed);
    }

    fn input_released(&self, cx: &mut AbilityCx<'_>) {
        self.script.note(Step::Released);
        cx.default_input_released();
    }

    fn active_input_released(&self, _: &mut AbilityCx<'_>) {
        self.script.note(Step::ActiveReleased);
    }

    fn ended(&self, _: &mut AbilityCx<'_>, cancelled: bool) {
        self.script.note(Step::Ended(cancelled));
    }

    fn granted(&self, _: &mut AbilityCx<'_>) {
        self.script.note(Step::Granted);
    }

    fn removed(&self, _: &mut AbilityCx<'_>) {
        self.script.note(Step::Removed);
    }

    fn avatar_changed(&self, _: &mut AbilityCx<'_>, _: Option<Actor>, _: Option<Actor>) {
        self.script.note(Step::AvatarChanged);
    }

    fn should_respond_to_event(&self, _: &EventData) -> bool {
        !self.script.ignores_events.get()
    }

    fn can_be_cancelled(&self) -> bool {
        !self.script.refuses_cancel.get()
    }

    fn renew(&mut self) {
        self.runs.set(0);
    }
}

pub fn ability(script: &Rc<Script>) -> AbilityDefinition {
    let script = Rc::clone(script);
    AbilityDefinition::new(Rc::new(move || {
        script.built.set(script.built.get() + 1);
        Some(Box::new(Scripted {
            script: Rc::clone(&script),
            runs: Cell::new(0),
        }) as Box<dyn Ability>)
    }))
}

/// Records the order of what a world says.
#[derive(Default)]
pub struct Log(pub RefCell<Vec<Notice>>);

impl Listener for Log {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        self.0.borrow_mut().push(notice.clone());
    }
}

pub fn small() -> Result<Rig, Fail> {
    rig_with(Limits {
        entities: 4,
        abilities: 8,
        instances: 2,
        ..Limits::default()
    })
}

impl Rig {
    pub fn give(&mut self, definition: AbilityDefinition) -> Result<AbilityHandle, Fail> {
        self.give_with(definition, GrantOptions::default())
    }

    pub fn give_with(
        &mut self,
        definition: AbilityDefinition,
        options: GrantOptions,
    ) -> Result<AbilityHandle, Fail> {
        self.world
            .grant(self.actor, &Rc::new(definition), options)
            .map_err(|_| Fail::Missing)
    }

    pub fn start(&mut self, handle: AbilityHandle) -> Result<ActivationId, Fail> {
        self.world
            .try_activate(handle, ActivationContext::default())
            .map_err(|_| Fail::Missing)
    }

    pub fn active(&self, handle: AbilityHandle) -> u32 {
        self.world
            .ability(handle)
            .map_or(0, |reading| reading.active_count)
    }

    pub fn granted(&self, handle: AbilityHandle) -> bool {
        self.world.ability(handle).is_some()
    }
}
