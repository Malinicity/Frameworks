//! Components a game writes itself.

use super::fixture::*;
use crate::attributes::fixture::ATTACK;
use gas_core::effects::{ApplicationStatus, Component, EffectDefinition, EffectSpec, HookId};
use gas_core::identity::{EffectHandle, EntityId};
use gas_core::world::{EffectHooks, World};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Default)]
struct Gate {
    said: Rc<RefCell<Vec<&'static str>>>,
    refuses_to_prepare: bool,
    invalid: bool,
    once: Cell<bool>,
}

impl EffectHooks for Gate {
    fn validate(&self, _: &EffectDefinition) -> bool {
        !self.invalid
    }

    fn allows_duplicates(&self) -> bool {
        !self.once.get()
    }

    fn prepare(&self, _: &World, _: EntityId, _: &EffectSpec) -> bool {
        self.said.borrow_mut().push("prepare");
        !self.refuses_to_prepare
    }

    fn discard(&self, _: &World, _: EntityId, _: &EffectSpec) {
        self.said.borrow_mut().push("discard");
    }

    fn applied(&self, _: &mut World, _: EntityId, _: Option<EffectHandle>, _: &Rc<EffectSpec>) {
        self.said.borrow_mut().push("applied");
    }

    fn removed(&self, _: &mut World, _: EntityId, _: Option<EffectHandle>, _: &Rc<EffectSpec>) {
        self.said.borrow_mut().push("removed");
    }
}

fn gated(ids: &[u32]) -> EffectDefinition {
    let mut made = infinite(vec![add(ATTACK, 5.0)]);
    made.components = ids
        .iter()
        .map(|id| Component::Custom(HookId(*id)))
        .collect();
    made
}

#[test]
fn a_component_hears_its_effect_arrive_and_leave() -> Outcome {
    let mut rig = rig()?;
    let gate = Gate::default();
    let said = gate.said.clone();
    rig.world.register_hooks(HookId(1), Rc::new(gate));
    let handle = rig.hold(gated(&[1]))?;
    assert_eq!(rig.world.remove_effect(handle, None), Ok(()));
    assert_eq!(*said.borrow(), ["prepare", "applied", "removed"]);
    Ok(())
}

#[test]
fn what_was_prepared_is_discarded_when_a_later_component_refuses() -> Outcome {
    let mut rig = rig()?;
    let first = Gate::default();
    let said = first.said.clone();
    let second = Gate {
        said: said.clone(),
        refuses_to_prepare: true,
        ..Gate::default()
    };
    rig.world.register_hooks(HookId(1), Rc::new(first));
    rig.world.register_hooks(HookId(2), Rc::new(second));
    let refused = rig.apply(gated(&[1, 2]));
    assert_eq!(refused.status, ApplicationStatus::ComponentRejected);
    assert_eq!(*said.borrow(), ["prepare", "prepare", "discard"]);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    Ok(())
}

#[test]
fn a_component_judges_the_definition_it_is_on() -> Outcome {
    let mut rig = rig()?;
    assert_eq!(
        rig.apply(gated(&[1])).status,
        ApplicationStatus::InvalidDefinition
    );
    let gate = Gate {
        invalid: true,
        ..Gate::default()
    };
    rig.world.register_hooks(HookId(1), Rc::new(gate));
    assert_eq!(
        rig.apply(gated(&[1])).status,
        ApplicationStatus::InvalidDefinition
    );
    let gate = Gate::default();
    gate.once.set(true);
    rig.world.register_hooks(HookId(1), Rc::new(gate));
    assert!(rig.apply(gated(&[1])).is_ok());
    assert_eq!(
        rig.apply(gated(&[1, 1])).status,
        ApplicationStatus::InvalidDefinition
    );
    Ok(())
}
