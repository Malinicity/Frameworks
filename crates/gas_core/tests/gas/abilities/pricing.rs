//! A price asked about and a price paid: one formula, and storage of its own for each commit.

use super::fixture::{Script, ability, small};
use crate::attributes::fixture::{HEALTH, MANA, MAX_MANA};
use crate::world::fixture::Outcome;
use gas_core::attributes::AttributeRef;
use gas_core::identity::{AbilityHandle, AttributeId};
use gas_core::magnitudes::Scalable;
use gas_core::world::{
    AbilityDefinition, CommitOutcome, CommitStatus, Cost, CostMode, CostStatus, CustomCost,
    PreparedCost, World,
};
use std::cell::Cell;
use std::rc::Rc;

fn cost(attribute: AttributeId, amount: f64) -> Cost {
    Cost {
        mode: CostMode::Absolute,
        target: attribute,
        reference: None,
        amount: Scalable::flat(amount),
    }
}

/// An ability that waits and costs what `costs` say.
fn paying(costs: Vec<Cost>) -> AbilityDefinition {
    let mut made = ability(&Script::waiting());
    made.costs = costs;
    made
}

/// A custom cost that pays for another ability while its own is being paid, then refuses.
struct Nested(Cell<Option<AbilityHandle>>);

struct Inner(Option<AbilityHandle>);

impl CustomCost for Nested {
    fn prepare(&self, _: &mut World, _: AbilityHandle, _: f64) -> Option<Box<dyn PreparedCost>> {
        Some(Box::new(Inner(self.0.get())))
    }
}

impl PreparedCost for Inner {
    fn commit(&mut self, world: &mut World) -> CommitOutcome {
        let paid = self
            .0
            .is_some_and(|other| world.commit_ability(other).status == CommitStatus::Success);
        if paid {
            CommitOutcome::RefusedNeedsRollback
        } else {
            CommitOutcome::RefusedUnchanged
        }
    }

    fn rollback(&mut self, _: &mut World) -> bool {
        true
    }
}

#[test]
fn a_commit_inside_a_commit_undoes_only_its_own_writes() -> Outcome {
    let mut rig = small()?;
    let inner = rig.give(paying(vec![cost(HEALTH, 1.0)]))?;
    rig.start(inner)?;
    let mut outer = paying(vec![cost(MANA, 10.0)]);
    outer.custom_costs = vec![Rc::new(Nested(Cell::new(Some(inner))))];
    let outer = rig.give(outer)?;
    rig.start(outer)?;
    assert_eq!(
        rig.world.commit_ability(outer).status,
        CommitStatus::CostApplicationFailed
    );
    assert_eq!((rig.base(MANA)?, rig.base(HEALTH)?), (50.0, 99.0));
    Ok(())
}

#[test]
fn asking_whether_a_price_fits_answers_as_the_receipt_does() -> Outcome {
    let mut rig = small()?;
    // Two terms on one attribute, one of them a share: together they are the whole balance.
    let share = Cost {
        mode: CostMode::PercentOfBase,
        target: MANA,
        reference: Some(AttributeRef {
            set: None,
            attribute: MAX_MANA,
        }),
        amount: Scalable::flat(0.25),
    };
    let handle = rig.give(paying(vec![share, cost(MANA, 25.0)]))?;
    for (balance, fits) in [(50.0, true), (49.0, false), (50.0, true)] {
        rig.set_base(MANA, balance)?;
        let preview = rig.world.preview_cost(handle).status;
        let asked = rig.world.can_activate(handle);
        assert_eq!(preview == CostStatus::Ok, fits);
        assert_eq!(asked.is_ok(), fits);
        assert_eq!(rig.base(MANA)?, balance);
    }
    Ok(())
}
