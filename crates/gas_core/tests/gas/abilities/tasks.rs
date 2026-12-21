//! Waiting: what wakes a run, once, and what stops waiting with it.

use super::fixture::{Script, ability, small};
use crate::attributes::fixture::{ATTACK, DEFENSE, MANA, MAX_MANA};
use crate::world::fixture::{Fail, Outcome as Result, Rig, add, infinite, lasting, stacked};
use gas_core::identity::{AbilityHandle, EntityId, TaskId};
use gas_core::signals::EventData;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, CancelReason, Comparison, Cost, CostMode, Direction,
    Edge, EntitySetup, Flow, GroupMode, InputKey, InstancingPolicy, Outcome, Payload, Removal,
    Task, TaskCx, TaskError, TaskStep, Wait, Wake, Which,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the runs of one definition wait for and what woke them.
#[derive(Default)]
pub struct Waits {
    wanted: RefCell<Vec<Wait>>,
    group: Cell<Option<GroupMode>>,
    started: RefCell<Vec<TaskId>>,
    refused: RefCell<Vec<TaskError>>,
    woke: RefCell<Vec<Wake>>,
    /// Return from the activation on the first wake.
    finishes: Cell<bool>,
    activating: Cell<bool>,
    woke_inside: Cell<bool>,
}

impl Waits {
    pub fn of(wanted: Vec<Wait>) -> Rc<Self> {
        let waits = Self::default();
        *waits.wanted.borrow_mut() = wanted;
        Rc::new(waits)
    }

    fn woken(&self) -> usize {
        self.woke.borrow().len()
    }

    pub fn first(&self) -> Option<TaskId> {
        self.started.borrow().first().copied()
    }

    pub fn last(&self) -> Option<(Outcome, Payload)> {
        self.woke
            .borrow()
            .last()
            .map(|wake| (wake.outcome, wake.payload.clone()))
    }
}

struct Waiter(Rc<Waits>);

impl Ability for Waiter {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let waits = &self.0;
        waits.activating.set(true);
        let wanted = waits.wanted.borrow().clone();
        let mut made = Vec::new();
        for wait in wanted {
            match cx.wait(wait) {
                Ok(task) => made.push(task),
                Err(error) => waits.refused.borrow_mut().push(error),
            }
        }
        if let Some(mode) = waits.group.get() {
            match cx.group(mode, &made) {
                Ok(task) => made.push(task),
                Err(error) => waits.refused.borrow_mut().push(error),
            }
        }
        waits.started.borrow_mut().extend(made);
        waits.activating.set(false);
        Flow::Waiting
    }

    fn resume(&self, _: &mut AbilityCx<'_>, wake: Wake) -> Flow {
        if self.0.activating.get() {
            self.0.woke_inside.set(true);
        }
        self.0.woke.borrow_mut().push(wake);
        if self.0.finishes.get() {
            Flow::Returned
        } else {
            Flow::Waiting
        }
    }
}

pub fn waiter(waits: &Rc<Waits>) -> AbilityDefinition {
    let waits = Rc::clone(waits);
    AbilityDefinition::new(Rc::new(move || {
        Some(Box::new(Waiter(Rc::clone(&waits))) as Box<dyn Ability>)
    }))
}

fn waiting(rig: &mut Rig, waits: &Rc<Waits>) -> std::result::Result<AbilityHandle, Fail> {
    let handle = rig.give(waiter(waits))?;
    rig.start(handle)?;
    Ok(handle)
}

fn other(rig: &mut Rig) -> std::result::Result<EntityId, Fail> {
    Ok(rig.world.spawn(&EntitySetup::default())?)
}

#[test]
fn each_wait_wakes_once() -> Result {
    let mut rig = small()?;
    let tags = rig.tags;
    let waits = Waits::of(vec![
        Wait::TagAdded {
            tag: tags.marked,
            on: None,
        },
        Wait::Attribute {
            attribute: ATTACK,
            on: None,
        },
        Wait::Delay(0.5),
        Wait::AttributeThreshold {
            attribute: ATTACK,
            comparison: Comparison::Greater,
            value: 12.0,
            immediately: false,
        },
    ]);
    waiting(&mut rig, &waits)?;
    rig.world.add_tag(rig.actor, tags.marked);
    rig.world.add_tag(rig.actor, tags.marked);
    assert_eq!(waits.woken(), 1);
    rig.hold(infinite(vec![add(ATTACK, 1.0)]))?;
    assert!(matches!(
        waits.last(),
        Some((Outcome::Succeeded, Payload::Attribute { old, new, .. })) if old == 10.0 && new == 11.0
    ));
    rig.hold(infinite(vec![add(ATTACK, 5.0)]))?;
    assert_eq!(waits.woken(), 3);
    assert!(matches!(
        waits.last(),
        Some((Outcome::Succeeded, Payload::Value(value))) if value == 16.0
    ));
    rig.tick(0.4);
    assert_eq!(waits.woken(), 3);
    rig.tick(0.2);
    rig.tick(1.0);
    assert_eq!(waits.woken(), 4);
    Ok(())
}

#[test]
fn a_condition_already_true_wakes_after_activate_returns() -> Result {
    let mut rig = small()?;
    let waits = Waits::of(vec![
        Wait::AttributeThreshold {
            attribute: ATTACK,
            comparison: Comparison::GreaterOrEqual,
            value: 10.0,
            immediately: true,
        },
        Wait::AttributeRatio {
            of: MANA,
            over: MAX_MANA,
            direction: Direction::AtOrBelow,
            ratio: 0.6,
        },
    ]);
    waiting(&mut rig, &waits)?;
    assert_eq!(waits.woken(), 2);
    assert!(!waits.woke_inside.get());
    Ok(())
}

#[test]
fn a_returned_wake_ends_the_run_and_drops_the_other_waits() -> Result {
    let mut rig = small()?;
    let waits = Waits::of(vec![Wait::Delay(1.0), Wait::External]);
    waits.finishes.set(true);
    let handle = waiting(&mut rig, &waits)?;
    rig.tick(1.0);
    assert_eq!((waits.woken(), rig.active(handle)), (1, 0));
    let dropped = waits
        .started
        .borrow()
        .get(1)
        .copied()
        .ok_or(Fail::Missing)?;
    assert_eq!(rig.world.complete(dropped, true), Err(TaskError::Unknown));
    assert_eq!(waits.woken(), 1);
    Ok(())
}

#[test]
fn external_completion_wakes_once_and_cancel_says_why() -> Result {
    let mut rig = small()?;
    let waits = Waits::of(vec![
        Wait::External,
        Wait::External,
        Wait::Until {
            condition: Rc::new(|_, _| false),
            give_up_after: 1.0,
        },
    ]);
    waiting(&mut rig, &waits)?;
    let (first, second) = match waits.started.borrow().as_slice() {
        [first, second, _] => (*first, *second),
        _ => return Err(Fail::Missing),
    };
    assert_eq!(rig.world.complete(first, true), Ok(()));
    assert_eq!(rig.world.complete(first, true), Err(TaskError::Unknown));
    assert_eq!(rig.world.complete(second, false), Ok(()));
    assert!(matches!(
        waits.last(),
        Some((Outcome::Cancelled(CancelReason::Manual), _))
    ));
    rig.tick(1.0);
    assert!(matches!(
        waits.last(),
        Some((Outcome::Cancelled(CancelReason::Ended), _))
    ));
    assert_eq!(waits.woken(), 3);
    Ok(())
}

#[test]
fn any_takes_the_first_and_all_needs_every_member() -> Result {
    let mut rig = small()?;
    let tags = rig.tags;
    let members = vec![
        Wait::Delay(5.0),
        Wait::TagAdded {
            tag: tags.marked,
            on: None,
        },
    ];
    let any = Waits::of(members.clone());
    any.group.set(Some(GroupMode::Any));
    let all = Waits::of(members);
    all.group.set(Some(GroupMode::All));
    waiting(&mut rig, &any)?;
    waiting(&mut rig, &all)?;
    rig.world.add_tag(rig.actor, tags.marked);
    assert_eq!((any.woken(), all.woken()), (1, 0));
    assert!(matches!(
        any.last(),
        Some((Outcome::Succeeded, Payload::Winner { index: 1, .. }))
    ));
    rig.tick(5.0);
    assert_eq!((any.woken(), all.woken()), (1, 1));
    assert!(matches!(all.last(), Some((Outcome::Succeeded, _))));
    Ok(())
}

#[test]
fn ending_a_run_releases_only_its_own_waits() -> Result {
    let mut rig = small()?;
    let waits = Waits::of(vec![Wait::External]);
    let mut definition = waiter(&waits);
    definition.instancing_policy = InstancingPolicy::PerExecution;
    let handle = rig.give(definition)?;
    let first = rig.start(handle)?;
    rig.start(handle)?;
    let (ended, kept) = match waits.started.borrow().as_slice() {
        [ended, kept] => (*ended, *kept),
        _ => return Err(Fail::Missing),
    };
    assert!(rig.world.end_run(handle, first, false));
    assert_eq!(rig.world.complete(ended, true), Err(TaskError::Unknown));
    assert_eq!(rig.world.complete(kept, true), Ok(()));
    assert_eq!(waits.woken(), 1);
    Ok(())
}

/// Counts how often it is told to stop.
#[derive(Default)]
struct Probe {
    advanced: Cell<u32>,
    cancelled: Cell<u32>,
}

impl Task for Probe {
    fn start(&self, _: &mut TaskCx<'_>) -> TaskStep {
        TaskStep::Pending
    }

    fn advance(&self, _: &mut TaskCx<'_>, _: f64) -> TaskStep {
        self.advanced.set(self.advanced.get() + 1);
        TaskStep::Pending
    }

    fn cancel(&self, _: &mut TaskCx<'_>) {
        self.cancelled.set(self.cancelled.get() + 1);
    }
}

struct Holder(Rc<Probe>);

impl Ability for Holder {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let task: Rc<dyn Task> = self.0.clone();
        // A refusal shows as a probe that is never advanced.
        let _task = cx.run(task);
        Flow::Waiting
    }
}

#[test]
fn disposing_cancels_a_task_of_the_games_once() -> Result {
    let mut rig = small()?;
    let probe = Rc::new(Probe::default());
    let held = Rc::clone(&probe);
    let definition = AbilityDefinition::new(Rc::new(move || {
        Some(Box::new(Holder(Rc::clone(&held))) as Box<dyn Ability>)
    }));
    let handle = rig.give(definition)?;
    rig.start(handle)?;
    rig.tick(0.1);
    assert_eq!(probe.advanced.get(), 1);
    assert!(rig.world.dispose(rig.actor).is_ok());
    assert_eq!(probe.cancelled.get(), 1);
    Ok(())
}

#[test]
fn a_repeat_counts_and_catches_up() -> Result {
    let mut rig = small()?;
    let waits = Waits::of(vec![Wait::Repeat {
        interval: 0.1,
        times: 3,
    }]);
    waiting(&mut rig, &waits)?;
    rig.tick(0.25);
    assert_eq!(waits.woken(), 2);
    assert!(matches!(
        waits.last(),
        Some((Outcome::Progress, Payload::Repeated(1)))
    ));
    rig.tick(1.0);
    assert!(matches!(waits.last(), Some((Outcome::Succeeded, _))));
    assert_eq!(waits.woken(), 4);
    Ok(())
}

#[test]
fn inputs_confirm_and_cancel_wake_their_waits() -> Result {
    let mut rig = small()?;
    let waits = Waits::of(vec![
        Wait::Input {
            input: InputKey::Own,
            edge: Edge::Released,
        },
        Wait::ConfirmCancel {
            confirm: Some(7),
            cancel: None,
        },
    ]);
    let handle = rig.give(waiter(&waits))?;
    assert!(rig.world.bind_ability_input(handle, 3, false));
    rig.start(handle)?;
    rig.world.press(rig.actor, 3);
    assert_eq!(waits.woken(), 0);
    rig.world.release(rig.actor, 3);
    assert_eq!(waits.woken(), 1);
    rig.world.cancel_input(rig.actor);
    assert!(matches!(
        waits.last(),
        Some((Outcome::Succeeded, Payload::Confirmed(false)))
    ));
    Ok(())
}

#[test]
fn effects_wake_when_applied_stacked_removed_and_refused() -> Result {
    let mut rig = small()?;
    let held = Rc::new(stacked(lasting(vec![add(DEFENSE, 1.0)], 9.0), 3));
    let first = rig.share(&held).handle.ok_or(Fail::Missing)?;
    let waits = Waits::of(vec![
        Wait::StackChanged { effect: first },
        Wait::EffectRemoved {
            which: Removal::One(first),
            on: None,
        },
        Wait::EffectApplied {
            query: None,
            on: None,
            periodic: false,
            once: false,
        },
    ]);
    waiting(&mut rig, &waits)?;
    rig.share(&held);
    assert!(waits.woke.borrow().iter().any(|wake| matches!(
        wake.payload,
        Payload::Stacks {
            before: 1,
            after: 2
        }
    )));
    assert_eq!(waits.woken(), 2);
    assert!(rig.world.remove_effect(first, None).is_ok());
    assert!(matches!(
        waits.last(),
        Some((Outcome::Succeeded, Payload::EffectRemoved { .. }))
    ));
    Ok(())
}

#[test]
fn abilities_wake_on_activation_commit_and_end() -> Result {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut watched = ability(&script);
    watched.costs = vec![Cost {
        mode: CostMode::Absolute,
        target: MANA,
        reference: None,
        amount: gas_core::magnitudes::Scalable::flat(1.0),
    }];
    let watched = rig.give(watched)?;
    let waits = Waits::of(vec![
        Wait::Activated {
            which: Which::One(watched),
            on: None,
        },
        Wait::Committed {
            handle: Some(watched),
            on: None,
        },
        Wait::Ended {
            which: Which::One(watched),
            on: None,
        },
    ]);
    waiting(&mut rig, &waits)?;
    rig.start(watched)?;
    rig.world.commit_ability(watched);
    rig.world.end_ability(watched, true);
    assert_eq!(waits.woken(), 3);
    assert!(matches!(
        waits.last(),
        Some((
            Outcome::Succeeded,
            Payload::AbilityEnded {
                cancelled: false,
                ..
            }
        ))
    ));
    Ok(())
}

#[test]
fn events_reach_local_and_distant_waits() -> Result {
    let mut rig = small()?;
    let tags = rig.tags;
    let far = other(&mut rig)?;
    let waits = Waits::of(vec![
        Wait::Event {
            tag: tags.marked,
            once: false,
            exact: false,
            from: None,
        },
        Wait::Event {
            tag: tags.marked,
            once: true,
            exact: true,
            from: Some(far),
        },
    ]);
    waiting(&mut rig, &waits)?;
    assert!(rig.world.send_event(rig.actor, EventData::new(tags.marked)));
    assert!(rig.world.send_event(rig.actor, EventData::new(tags.marked)));
    assert!(rig.world.send_event(far, EventData::new(tags.marked)));
    assert!(rig.world.send_event(far, EventData::new(tags.marked)));
    assert_eq!(waits.woken(), 3);
    Ok(())
}

#[test]
fn a_full_table_refuses_and_a_late_signal_is_ignored() -> Result {
    let mut rig = small()?;
    let tags = rig.tags;
    let waits = Waits::of(vec![
        Wait::TagAdded {
            tag: tags.marked,
            on: None,
        };
        65
    ]);
    let handle = waiting(&mut rig, &waits)?;
    assert_eq!(
        waits.refused.borrow().as_slice(),
        [TaskError::CapacityExceeded]
    );
    rig.world.end_ability(handle, false);
    rig.world.add_tag(rig.actor, tags.marked);
    assert_eq!(waits.woken(), 0);
    Ok(())
}
