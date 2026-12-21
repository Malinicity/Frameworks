//! The attribute sets the original tests use.

use gas_core::attributes::{
    AggregatorPolicy, AttributeDeclaration, AttributeError, AttributeRules, Attributes,
    Contribution, ModifierOp, SetDefinition, SetId,
};
use gas_core::identity::AttributeId;
use std::rc::Rc;

pub const HEALTH: AttributeId = AttributeId::new(0);
pub const MAX_HEALTH: AttributeId = AttributeId::new(1);
pub const ATTACK: AttributeId = AttributeId::new(2);
pub const DEFENSE: AttributeId = AttributeId::new(3);
pub const MANA: AttributeId = AttributeId::new(4);
pub const MAX_MANA: AttributeId = AttributeId::new(5);
pub const FUEL: AttributeId = AttributeId::new(6);
pub const SPEED: AttributeId = AttributeId::new(7);
pub const DRIVER: SetId = SetId::new(0);
pub const VEHICLE: SetId = SetId::new(1);

pub type Outcome = Result<(), AttributeError>;

#[derive(Debug)]
pub struct Clamped;

fn clamp(id: AttributeId, proposed: f64, held: &Attributes) -> f64 {
    match id {
        HEALTH => {
            let capped = match held.current(MAX_HEALTH) {
                Some(ceiling) => proposed.min(ceiling),
                None => proposed,
            };
            capped.max(0.0)
        }
        MAX_HEALTH | MANA | ATTACK | DEFENSE => proposed.max(0.0),
        _ => proposed,
    }
}

impl AttributeRules for Clamped {
    fn pre_attribute_base_change(&self, id: AttributeId, proposed: f64, held: &Attributes) -> f64 {
        clamp(id, proposed, held)
    }

    fn pre_attribute_change(&self, id: AttributeId, proposed: f64, held: &Attributes) -> f64 {
        clamp(id, proposed, held)
    }
}

/// Health under its maximum, mana under health.
#[derive(Debug)]
pub struct Bounded(pub &'static [(AttributeId, AttributeId)]);

impl AttributeRules for Bounded {
    fn pre_attribute_base_change(&self, id: AttributeId, proposed: f64, _: &Attributes) -> f64 {
        if id == HEALTH {
            proposed.max(0.0)
        } else {
            proposed
        }
    }

    fn dependent_upper_bounds(&self) -> &[(AttributeId, AttributeId)] {
        self.0
    }
}

#[derive(Debug)]
pub struct Policy(pub AggregatorPolicy);

impl AttributeRules for Policy {
    fn aggregator_policy(&self, id: AttributeId) -> AggregatorPolicy {
        if id == SPEED {
            self.0
        } else {
            AggregatorPolicy::All
        }
    }
}

pub fn declared(id: AttributeId, base: f64) -> AttributeDeclaration {
    AttributeDeclaration {
        id,
        base,
        meta: false,
    }
}

pub fn driver_set(rules: Rc<dyn AttributeRules>) -> SetDefinition {
    SetDefinition {
        name: DRIVER,
        attributes: vec![
            declared(HEALTH, 100.0),
            declared(MAX_HEALTH, 100.0),
            declared(ATTACK, 10.0),
            declared(DEFENSE, 5.0),
            declared(MANA, 50.0),
            declared(MAX_MANA, 100.0),
        ],
        rules,
    }
}

pub fn holding(set: &SetDefinition) -> Result<Attributes, AttributeError> {
    let mut held = Attributes::with_capacity(16, 16);
    held.adopt(set, |_| {})?;
    held.initialize(|_, _| {})?;
    Ok(held)
}

pub fn driver() -> Result<Attributes, AttributeError> {
    holding(&driver_set(Rc::new(Clamped)))
}

pub fn term(
    attribute: AttributeId,
    op: ModifierOp,
    magnitude: f64,
    application: u64,
) -> Contribution {
    Contribution {
        attribute,
        op,
        magnitude,
        channel: 0,
        modifier_index: 0,
        application,
    }
}

/// Commit a base value and recompose, as the component does.
pub fn set_base(held: &mut Attributes, id: AttributeId, value: f64) -> Outcome {
    let write = held.stage_base_write(id, value)?;
    if !held.commit_batch(&[write]) {
        return Err(AttributeError::Stale);
    }
    held.recompose_all(false, |_, _| {})
}
