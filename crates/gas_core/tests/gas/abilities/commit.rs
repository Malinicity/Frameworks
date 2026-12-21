//! Paying for an ability and starting its cooldown, all or nothing.

use super::fixture::{Script, ability, small};
use crate::attributes::fixture::{HEALTH, MANA, MAX_MANA};
use crate::world::fixture::{Outcome, Rig, add, instant, lasting, turns};
use gas_core::attributes::{AttributeRef, ModifierOp};
use gas_core::effects::{Component, EffectDefinition};
use gas_core::identity::{AbilityHandle, AttributeId};
use gas_core::magnitudes::Scalable;
use gas_core::tags::TagId;
use gas_core::world::{
    AbilityDefinition, ActivationContext, ActivationError, CommitOutcome, CommitStatus, Cost,
    CostMode, CustomCost, Debug, Notice, PreparedCost, World,
};
use std::cell::RefCell;
use std::rc::Rc;

fn cost(attribute: AttributeId, amount: f64) -> Cost {
    Cost {
        mode: CostMode::Absolute,
        target: attribute,
        reference: None,
        amount: Scalable::flat(amount),
    }
}

fn percent(mode: CostMode, fraction: f64) -> Cost {
    Cost {
        mode,
        target: MANA,
        reference: Some(AttributeRef {
            set: None,
            attribute: MAX_MANA,
        }),
        amount: Scalable::flat(fraction),
    }
}

fn cooling(mut made: EffectDefinition, tag: TagId) -> Rc<EffectDefinition> {
    made.components = vec![Component::TargetTags(vec![tag])];
    Rc::new(made)
}

/// An ability that waits and costs `mana`.
fn paying(mana: f64) -> AbilityDefinition {
    let mut made = ability(&Script::waiting());
    made.costs = vec![cost(MANA, mana)];
    made
}

fn started(
    rig: &mut Rig,
    definition: AbilityDefinition,
) -> Result<AbilityHandle, crate::world::fixture::Fail> {
    let handle = rig.give(definition)?;
    rig.start(handle)?;
    Ok(handle)
}

fn commit(rig: &mut Rig, handle: AbilityHandle) -> CommitStatus {
    rig.world.commit_ability(handle).status
}

fn refusal(rig: &mut Rig, handle: AbilityHandle) -> Option<ActivationError> {
    rig.world
        .try_activate(handle, ActivationContext::default())
        .err()
}

#[test]
fn insufficient_refuses_without_change() -> Outcome {
    let mut rig = small()?;
    let poor = rig.give(paying(60.0))?;
    assert_eq!(
        refusal(&mut rig, poor),
        Some(ActivationError::InsufficientResources)
    );
    let tags = rig.tags;
    let mut definition = paying(30.0);
    definition.cooldown_effect = Some(cooling(lasting(Vec::new(), 2.0), tags.marked));
    let handle = started(&mut rig, definition)?;
    rig.set_base(MANA, 10.0)?;
    assert_eq!(
        commit(&mut rig, handle),
        CommitStatus::InsufficientResources
    );
    assert_eq!(rig.base(MANA)?, 10.0);
    assert_eq!(rig.count(), 0);
    Ok(())
}

#[test]
fn payment_happens_once() -> Outcome {
    let mut rig = small()?;
    let handle = started(&mut rig, paying(10.0))?;
    assert_eq!(commit(&mut rig, handle), CommitStatus::Success);
    assert_eq!(commit(&mut rig, handle), CommitStatus::AlreadyCommitted);
    assert_eq!(rig.base(MANA)?, 40.0);
    assert_eq!(
        rig.heard
            .count(|notice| matches!(notice, Notice::AbilityCommitted { .. })),
        2
    );
    rig.world.end_ability(handle, true);
    rig.start(handle)?;
    assert_eq!(commit(&mut rig, handle), CommitStatus::Success);
    assert_eq!(rig.base(MANA)?, 30.0);
    Ok(())
}

#[test]
fn commit_statuses_match_table() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;

    let mut unreferenced = paying(0.0);
    unreferenced.costs = vec![Cost {
        reference: None,
        ..percent(CostMode::PercentOfCurrent, 0.5)
    }];
    let mut beyond = paying(0.0);
    beyond.costs = vec![percent(CostMode::PercentOfBase, 1.5)];
    let mut growing = paying(1.0);
    growing.cost_effect = Some(Rc::new(instant(vec![add(MANA, 5.0)])));
    for definition in [unreferenced, beyond] {
        let handle = rig.give(definition)?;
        assert_eq!(
            refusal(&mut rig, handle),
            Some(ActivationError::InternalError)
        );
        assert_eq!(
            commit(&mut rig, handle),
            CommitStatus::InvalidCostDefinition
        );
    }
    let growing = started(&mut rig, growing)?;
    assert_eq!(
        commit(&mut rig, growing),
        CommitStatus::InvalidCostDefinition
    );

    let mut lingering = paying(1.0);
    lingering.cooldown_effect = Some(cooling(instant(Vec::new()), tags.marked));
    let lingering = started(&mut rig, lingering)?;
    assert_eq!(
        commit(&mut rig, lingering),
        CommitStatus::InvalidCooldownDefinition
    );

    let mut gated = paying(1.0);
    gated.shared_cooldown_tags = vec![tags.stunned];
    let gated = started(&mut rig, gated)?;
    rig.world.add_tag(rig.actor, tags.stunned);
    assert_eq!(commit(&mut rig, gated), CommitStatus::OnCooldown);

    let mut share = paying(0.0);
    share.costs = vec![percent(CostMode::PercentOfCurrent, 0.25)];
    let share = started(&mut rig, share)?;
    assert_eq!(commit(&mut rig, share), CommitStatus::Success);
    assert_eq!(rig.base(MANA)?, 25.0);
    Ok(())
}

/// A custom cost that writes down what happens to it.
struct Ledger {
    name: &'static str,
    log: Rc<RefCell<Vec<(&'static str, &'static str)>>>,
    outcome: CommitOutcome,
    /// A base written over while committing, as another system would.
    overwrites: Option<f64>,
}

struct Entry {
    name: &'static str,
    log: Rc<RefCell<Vec<(&'static str, &'static str)>>>,
    outcome: CommitOutcome,
    overwrites: Option<f64>,
    owner: gas_core::identity::EntityId,
}

impl CustomCost for Ledger {
    fn prepare(
        &self,
        _: &mut World,
        handle: AbilityHandle,
        _: f64,
    ) -> Option<Box<dyn PreparedCost>> {
        self.log.borrow_mut().push(("prepare", self.name));
        Some(Box::new(Entry {
            name: self.name,
            log: Rc::clone(&self.log),
            outcome: self.outcome,
            overwrites: self.overwrites,
            owner: handle.entity(),
        }))
    }
}

impl PreparedCost for Entry {
    fn commit(&mut self, world: &mut World) -> CommitOutcome {
        self.log.borrow_mut().push(("commit", self.name));
        if let Some(value) = self.overwrites
            && world.set_base(self.owner, MANA, value).is_err()
        {
            return CommitOutcome::RefusedUnchanged;
        }
        self.outcome
    }

    fn rollback(&mut self, _: &mut World) -> bool {
        self.log.borrow_mut().push(("rollback", self.name));
        true
    }
}

#[test]
fn custom_cost_failure_compensates_in_reverse() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let log = Rc::new(RefCell::new(Vec::new()));
    let ledger = |name, outcome| -> Rc<dyn CustomCost> {
        Rc::new(Ledger {
            name,
            log: Rc::clone(&log),
            outcome,
            overwrites: None,
        })
    };
    let mut definition = paying(10.0);
    definition.cooldown_effect = Some(cooling(lasting(Vec::new(), 2.0), tags.marked));
    definition.custom_costs = vec![
        ledger("first", CommitOutcome::Committed),
        ledger("second", CommitOutcome::RefusedNeedsRollback),
    ];
    let handle = started(&mut rig, definition)?;
    assert_eq!(
        commit(&mut rig, handle),
        CommitStatus::CostApplicationFailed
    );
    assert_eq!(rig.base(MANA)?, 50.0);
    assert_eq!(rig.count(), 0);
    assert!(!rig.has_tag(tags.marked));
    assert_eq!(
        log.borrow().as_slice(),
        [
            ("prepare", "first"),
            ("prepare", "second"),
            ("commit", "first"),
            ("commit", "second"),
            ("rollback", "second"),
            ("rollback", "first"),
        ]
    );
    Ok(())
}

#[test]
fn later_write_survives_compensation() -> Outcome {
    let mut rig = small()?;
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut definition = paying(10.0);
    definition.custom_costs = vec![Rc::new(Ledger {
        name: "meddler",
        log,
        outcome: CommitOutcome::RefusedUnchanged,
        overwrites: Some(99.0),
    })];
    let handle = started(&mut rig, definition)?;
    assert_eq!(commit(&mut rig, handle), CommitStatus::RollbackFailed);
    assert_eq!(rig.base(MANA)?, 99.0);
    Ok(())
}

#[test]
fn no_refund_after_accepted_payment() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let mut definition = paying(10.0);
    definition.cost_effect = Some(Rc::new(instant(vec![add(HEALTH, -1.0)])));
    definition.cooldown_effect = Some(cooling(lasting(Vec::new(), 2.0), tags.marked));
    let handle = started(&mut rig, definition)?;
    assert_eq!(commit(&mut rig, handle), CommitStatus::Success);
    rig.world.end_ability(handle, false);
    assert_eq!((rig.base(MANA)?, rig.base(HEALTH)?), (40.0, 99.0));
    assert!(rig.has_tag(tags.marked));
    Ok(())
}

#[test]
fn cooldown_boundaries_in_seconds_and_turns() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let mut timed = paying(1.0);
    timed.cooldown_effect = Some(cooling(lasting(Vec::new(), 2.0), tags.marked));
    let timed = started(&mut rig, timed)?;
    assert_eq!(commit(&mut rig, timed), CommitStatus::Success);
    rig.world.end_ability(timed, true);
    assert_eq!(refusal(&mut rig, timed), Some(ActivationError::OnCooldown));
    let state = rig.world.cooldown(timed);
    assert!(state.active && !state.infinite);
    assert_eq!((state.seconds_remaining, state.duration), (2.0, 2.0));
    assert_eq!(state.tags, [tags.marked]);
    rig.tick(1.5);
    assert_eq!(refusal(&mut rig, timed), Some(ActivationError::OnCooldown));
    rig.tick(0.5);
    assert!(!rig.world.cooldown(timed).active);
    rig.start(timed)?;

    let mut counted = paying(1.0);
    counted.cooldown_effect = Some(cooling(turns(Vec::new(), 2), tags.burning));
    let counted = started(&mut rig, counted)?;
    assert_eq!(commit(&mut rig, counted), CommitStatus::Success);
    rig.world.end_ability(counted, true);
    let state = rig.world.cooldown(counted);
    assert_eq!((state.turns_remaining, state.turns), (2, 2));
    rig.world.advance_turns(rig.actor, 1);
    assert_eq!(
        refusal(&mut rig, counted),
        Some(ActivationError::OnCooldown)
    );
    rig.world.advance_turns(rig.actor, 1);
    rig.start(counted)?;
    Ok(())
}

#[test]
fn shared_cooldown_tags_across_sources() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let shared = cooling(lasting(Vec::new(), 5.0), tags.marked);
    let mut first = paying(1.0);
    first.cooldown_effect = Some(Rc::clone(&shared));
    first.shared_cooldown_effects = vec![shared];
    let first = started(&mut rig, first)?;
    let mut second = paying(1.0);
    second.shared_cooldown_tags = vec![tags.marked];
    let second = rig.give(second)?;
    assert_eq!(commit(&mut rig, first), CommitStatus::Success);
    assert_eq!(rig.count(), 1, "a cooldown named twice starts once");
    assert_eq!(refusal(&mut rig, second), Some(ActivationError::OnCooldown));
    Ok(())
}

#[test]
fn preview_has_no_effects() -> Outcome {
    let mut rig = small()?;
    let mut definition = paying(0.0);
    definition.costs = vec![percent(CostMode::PercentOfBase, 0.25), cost(MANA, 5.0)];
    let handle = rig.give(definition)?;
    let said = rig.heard.0.borrow().len();
    let preview = rig.world.preview_cost(handle);
    let amounts: Vec<f64> = preview.entries.iter().map(|entry| entry.amount).collect();
    assert_eq!(amounts, [25.0, 5.0]);
    assert_eq!(
        preview.charge.as_ref().map(|charge| (
            charge.modifiers.len(),
            charge.modifiers.first().map(|held| held.operation)
        )),
        Some((1, Some(ModifierOp::Add)))
    );
    assert_eq!(rig.base(MANA)?, 50.0);
    assert_eq!(rig.heard.0.borrow().len(), said);
    Ok(())
}

#[test]
fn ignored_costs_and_cooldowns_start_and_take_nothing() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let mut definition = paying(60.0);
    definition.cooldown_effect = Some(cooling(lasting(Vec::new(), 2.0), tags.marked));
    let handle = rig.give(definition)?;
    rig.world.set_debug(Debug {
        ignore_costs: true,
        ignore_cooldowns: true,
    });
    rig.start(handle)?;
    assert_eq!(commit(&mut rig, handle), CommitStatus::Success);
    assert_eq!(rig.base(MANA)?, 50.0);
    assert_eq!(rig.count(), 0);
    assert!(!rig.world.cooldown(handle).active);
    // Switched back on, the same ability is costly again.
    rig.world.end_ability(handle, true);
    rig.world.set_debug(Debug::default());
    assert_eq!(
        refusal(&mut rig, handle),
        Some(ActivationError::InsufficientResources)
    );
    Ok(())
}
