//! Receipts and prices live in room the world keeps: one that is held stays as it was, and when
//! all of it is held the answer is a refusal that takes nothing.

use super::fixture::{Script, ability};
use crate::attributes::fixture::{Clamped, HEALTH, MANA, MAX_MANA, driver_set};
use crate::world::fixture::{Outcome, Rig, lasting, rig_with};
use gas_core::attributes::{AttributeRef, Profile};
use gas_core::effects::{Component, EffectSpec};
use gas_core::identity::{AbilityHandle, AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::world::{
    AbilityDefinition, ActivationContext, CommitOutcome, CommitResult, CommitStatus, Cost,
    CostMode, CostStatus, CustomCost, EntitySetup, GrantOptions, Limits, Listener, Notice,
    PreparedCost, World,
};
use std::cell::RefCell;
use std::rc::Rc;

fn room(receipts: u16) -> Limits {
    Limits {
        entities: 4,
        abilities: 8,
        instances: 2,
        receipts,
        ..Limits::default()
    }
}

fn cost(target: AttributeId, amount: f64) -> Cost {
    Cost {
        mode: CostMode::Absolute,
        target,
        reference: None,
        amount: Scalable::flat(amount),
    }
}

fn paying(costs: Vec<Cost>) -> AbilityDefinition {
    let mut made = ability(&Script::waiting());
    made.costs = costs;
    made
}

/// Commit what runs of `handle`, the receipt going to the caller alone: the rig's log of
/// notices would hold it as well.
fn commit(rig: &mut Rig, handle: AbilityHandle) -> Rc<CommitResult> {
    let receipt = rig.world.commit_ability(handle);
    rig.heard.0.borrow_mut().clear();
    receipt
}

/// Commit a new run of `handle` and end it.
fn paid(
    rig: &mut Rig,
    handle: AbilityHandle,
) -> Result<Rc<CommitResult>, crate::world::fixture::Fail> {
    rig.start(handle)?;
    let receipt = commit(rig, handle);
    rig.world.end_ability(handle, true);
    rig.heard.0.borrow_mut().clear();
    Ok(receipt)
}

/// What a receipt says was taken, term by term and in the charge.
fn told(receipt: &CommitResult) -> (Vec<f64>, Vec<f64>) {
    let Some(price) = &receipt.cost else {
        return (Vec::new(), Vec::new());
    };
    let terms = price.entries.iter().map(|entry| entry.amount).collect();
    let charged = price.charge.iter().flat_map(|charge| &charge.modifiers);
    let charged = charged
        .filter_map(|modifier| match &modifier.magnitude {
            Magnitude::Scalable(by) => Some(by.evaluate(1.0)),
            _ => None,
        })
        .collect();
    (terms, charged)
}

#[test]
fn held_receipts_and_prices_refuse_before_anything_is_paid() -> Outcome {
    let mut rig = rig_with(room(2))?;
    let marked = rig.tags.marked;
    let free = rig.give(paying(vec![cost(MANA, 5.0)]))?;
    let mut cooled = lasting(Vec::new(), 2.0);
    cooled.components = vec![Component::TargetTags(vec![marked])];
    let mut definition = paying(vec![cost(MANA, 5.0)]);
    definition.cooldown_effect = Some(Rc::new(cooled));
    let handle = rig.give(definition)?;

    let first = paid(&mut rig, free)?;
    let second = paid(&mut rig, free)?;
    rig.start(handle)?;
    let refused = commit(&mut rig, handle);
    assert_eq!(refused.status, CommitStatus::CapacityExceeded);
    assert!(refused.cost.is_none() && refused.cooldowns.is_empty());
    let marks = |rig: &Rig| rig.world.tags(rig.actor).map(|held| held.count(marked));
    assert_eq!((rig.current(MANA)?, marks(&rig)), (40.0, Some(0)));

    // The refusal did not use up the run: with a receipt let go, it pays.
    drop(first);
    let third = commit(&mut rig, handle);
    assert_eq!(third.status, CommitStatus::Success);
    assert_eq!((rig.current(MANA)?, marks(&rig)), (35.0, Some(1)));
    assert_eq!(told(&second), (vec![5.0], vec![-5.0]));

    let previews = [rig.world.preview_cost(free), rig.world.preview_cost(free)];
    assert!(previews.iter().all(|held| held.status == CostStatus::Ok));
    let refused = rig.world.preview_cost(free);
    assert_eq!(refused.status, CostStatus::CapacityExceeded);
    let checks = [rig.world.check_cost(free), rig.world.check_cost(free)];
    assert!(checks.iter().all(|held| held.status.is_ok()));
    let refused = rig.world.check_cost(free);
    assert_eq!(refused.status, Err(CommitStatus::CapacityExceeded));
    // Neither a held check nor a held preview is what a commit writes in.
    assert!(rig.world.can_activate(free).is_ok());
    Ok(())
}

/// Keeps the spec of the last effect received.
#[derive(Default)]
struct Received(RefCell<Option<Rc<EffectSpec>>>);

impl Listener for Received {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::Received { spec, .. } = notice {
            *self.0.borrow_mut() = Some(Rc::clone(spec));
        }
    }
}

#[test]
fn a_held_charge_or_spec_keeps_its_room_out() -> Outcome {
    let mut rig = rig_with(room(1))?;
    let handle = rig.give(paying(vec![cost(MANA, 5.0)]))?;
    let receipt = paid(&mut rig, handle)?;
    let charge = receipt.cost.as_ref().and_then(|price| price.charge.clone());
    drop(receipt);
    assert_eq!(
        paid(&mut rig, handle)?.status,
        CommitStatus::CapacityExceeded
    );
    assert_eq!(charge.map(|held| held.modifiers.len()), Some(1));
    assert_eq!(paid(&mut rig, handle)?.status, CommitStatus::Success);

    let heard = Rc::new(Received::default());
    rig.world.listen(rig.actor, heard.clone());
    assert_eq!(paid(&mut rig, handle)?.status, CommitStatus::Success);
    assert_eq!(
        paid(&mut rig, handle)?.status,
        CommitStatus::CapacityExceeded
    );
    let spec = heard.0.borrow_mut().take();
    assert_eq!(spec.map(|held| held.definition.modifiers.len()), Some(1));
    assert_eq!(paid(&mut rig, handle)?.status, CommitStatus::Success);
    assert_eq!(rig.current(MANA)?, 30.0);
    Ok(())
}

/// Keeps the spec of every effect received that grants a tag, as a combat log would.
#[derive(Default)]
struct Log(RefCell<Vec<Rc<EffectSpec>>>);

impl Listener for Log {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::Received { spec, .. } = notice
            && spec.definition.granted_tags().next().is_some()
        {
            self.0.borrow_mut().push(Rc::clone(spec));
        }
    }
}

#[test]
fn held_cooldown_specs_refuse_before_anything_starts_or_is_paid() -> Outcome {
    let mut rig = rig_with(room(2))?;
    let marked = rig.tags.marked;
    let mut cooled = lasting(Vec::new(), 2.0);
    cooled.components = vec![Component::TargetTags(vec![marked])];
    let mut definition = paying(vec![cost(MANA, 5.0)]);
    definition.cooldown_effect = Some(Rc::new(cooled));
    let handle = rig.give(definition)?;
    let log = Rc::new(Log::default());
    rig.world.listen(rig.actor, log.clone());

    // The owner's own room and the two spares of the world.
    for _ in 0..3 {
        let receipt = paid(&mut rig, handle)?;
        assert_eq!(receipt.status, CommitStatus::Success);
        rig.world.advance(rig.actor, 3.0, None);
    }
    let held = log.0.borrow().len();
    let refused = paid(&mut rig, handle)?;
    assert_eq!(refused.status, CommitStatus::CapacityExceeded);
    assert!(refused.cooldowns.is_empty());
    let marks = |rig: &Rig| rig.world.tags(rig.actor).map(|held| held.count(marked));
    assert_eq!((rig.current(MANA)?, marks(&rig)), (35.0, Some(0)));
    assert_eq!(log.0.borrow().len(), held);

    // With the specs let go, their room is written again.
    log.0.borrow_mut().clear();
    assert_eq!(paid(&mut rig, handle)?.status, CommitStatus::Success);
    assert_eq!((rig.current(MANA)?, marks(&rig)), (30.0, Some(1)));
    Ok(())
}

/// A cost that is prepared and then says no, after the price was taken.
struct Declines;

impl CustomCost for Declines {
    fn prepare(&self, _: &mut World, _: AbilityHandle, _: f64) -> Option<Box<dyn PreparedCost>> {
        Some(Box::new(Declines))
    }
}

impl PreparedCost for Declines {
    fn commit(&mut self, _: &mut World) -> CommitOutcome {
        CommitOutcome::RefusedUnchanged
    }

    fn rollback(&mut self, _: &mut World) -> bool {
        true
    }
}

#[test]
fn two_kept_receipts_outlive_a_later_rollback_in_both_profiles() -> Outcome {
    for profile in [Profile::Native, Profile::ChannelFolded] {
        let mut rig = rig_with(room(4))?;
        rig.actor = rig.world.spawn(&EntitySetup {
            sets: vec![driver_set(Rc::new(Clamped)).into()],
            profile,
            ..EntitySetup::default()
        })?;
        // Two fractional terms on one attribute, one of them a share of another.
        let share = Cost {
            mode: CostMode::PercentOfBase,
            target: MANA,
            reference: Some(AttributeRef {
                set: None,
                attribute: MAX_MANA,
            }),
            amount: Scalable::flat(0.025),
        };
        let costs = vec![share, cost(MANA, 2.25), cost(HEALTH, 0.5)];
        let handle = rig.give(paying(costs.clone()))?;
        let mut declined = paying(costs);
        declined.custom_costs = vec![Rc::new(Declines)];
        let declined = rig
            .world
            .grant(rig.actor, &Rc::new(declined), GrantOptions::default())
            .map_err(|_| crate::world::fixture::Fail::Missing)?;
        let start = (rig.current(MANA)?, rig.current(HEALTH)?);

        let first = paid(&mut rig, handle)?;
        let second = paid(&mut rig, handle)?;
        let charged = told(&first);
        assert_eq!(charged.0.len(), 3);
        assert_eq!(charged.1.len(), 2, "{profile:?}");
        let after = (rig.current(MANA)?, rig.current(HEALTH)?);
        let each = (charged.0.iter().take(2).sum::<f64>(), 0.5);
        assert_eq!(after, (start.0 - 2.0 * each.0, start.1 - 2.0 * each.1));

        rig.world
            .try_activate(declined, ActivationContext::default())
            .map_err(|_| crate::world::fixture::Fail::Missing)?;
        let failed = rig.world.commit_ability(declined);
        assert_eq!(failed.status, CommitStatus::CostApplicationFailed);
        assert_eq!((rig.current(MANA)?, rig.current(HEALTH)?), after);
        assert_eq!(told(&first), charged);
        assert_eq!(told(&second), charged);
        assert!(!Rc::ptr_eq(&first, &second) && !Rc::ptr_eq(&first, &failed));
        assert_eq!(first.status, CommitStatus::Success);
    }
    Ok(())
}
