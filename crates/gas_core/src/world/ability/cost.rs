//! What an ability costs: the authored terms, their price for one owner and
//! the rules a charge and a cooldown have to keep.

use super::answers::PriceRoom;
use crate::attributes::{AttributeRef, ModifierOp};
use crate::effects::{Component, DurationPolicy, EffectDefinition, Modifier};
use crate::identity::{AbilityHandle, AttributeId, EntityId};
use crate::magnitudes::{Magnitude, Scalable};
use crate::tags::{TagId, TagQuery};
use crate::values::{is_equal_approx, is_zero_approx};
use crate::world::World;
use std::any::Any;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CostMode {
    #[default]
    Absolute,
    PercentOfBase,
    PercentOfCurrent,
}

#[derive(Clone, Debug)]
pub struct Cost {
    pub mode: CostMode,
    pub target: AttributeId,
    /// What a percentage is taken of; an absolute cost names none.
    pub reference: Option<AttributeRef>,
    pub amount: Scalable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CostStatus {
    #[default]
    Ok,
    InvalidDefinition,
    TargetNotFound,
    ReferenceNotFound,
    NonFinite,
    PercentOutOfRange,
    Insufficient,
    /// Every price the world keeps room for is held.
    CapacityExceeded,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CostEntry {
    pub target: AttributeId,
    pub mode: CostMode,
    pub reference_value: f64,
    pub authored: f64,
    pub amount: f64,
}

/// The price of a list of costs for one owner now.
#[derive(Clone, Debug, Default)]
pub struct ResolvedCost {
    pub status: CostStatus,
    pub entries: Vec<CostEntry>,
    /// The instant effect that takes it, when there is anything to take.
    pub charge: Option<Rc<EffectDefinition>>,
}

impl ResolvedCost {
    /// What an ability costs while costs are ignored.
    fn free() -> Self {
        Self::refused(CostStatus::Ok)
    }

    fn refused(status: CostStatus) -> Self {
        Self {
            status,
            ..Self::default()
        }
    }
}

/// How a cost of the game's own answers before paying.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomCheck {
    Allowed,
    Refused(Option<TagId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitOutcome {
    RefusedUnchanged,
    Committed,
    RefusedNeedsRollback,
}

/// A cost the game pays itself, such as an item from an inventory.
pub trait CustomCost {
    fn check(&self, _world: &World, _handle: AbilityHandle, _level: f64) -> CustomCheck {
        CustomCheck::Allowed
    }

    /// Get ready to pay; `None` refuses.
    fn prepare(
        &self,
        world: &mut World,
        handle: AbilityHandle,
        level: f64,
    ) -> Option<Box<dyn PreparedCost>>;

    /// `prepare`, offered one this cost prepared before and that settled. Preparing in it, found
    /// by its type, allocates nothing.
    fn prepare_in(
        &self,
        world: &mut World,
        handle: AbilityHandle,
        level: f64,
        spare: Option<Box<dyn PreparedCost>>,
    ) -> Option<Box<dyn PreparedCost>> {
        drop(spare);
        self.prepare(world, handle, level)
    }
}

pub trait PreparedCost: Any {
    fn commit(&mut self, world: &mut World) -> CommitOutcome;

    /// Give back what `commit` took; false when it cannot.
    fn rollback(&mut self, world: &mut World) -> bool;

    /// The commit is over: let go of what this holds. True to be offered again to the cost that
    /// prepared it.
    fn settle(&mut self) -> bool {
        false
    }
}

/// The price of one authored term.
fn price(authored: f64, reference: f64, fractional: bool) -> Result<f64, CostStatus> {
    let mut amount = authored;
    if fractional {
        if !(0.0..=1.0).contains(&authored) {
            return Err(CostStatus::PercentOutOfRange);
        }
        amount *= reference;
    }
    if !amount.is_finite() {
        return Err(CostStatus::NonFinite);
    }
    Ok(amount.max(0.0))
}

/// An instant effect with nothing to take yet.
pub(super) fn empty_charge() -> Rc<EffectDefinition> {
    Rc::new(EffectDefinition::new(DurationPolicy::Instant))
}

/// Write into `charge` one instant modifier per attribute that has something to pay, keeping the
/// room it had; `totals` is only room to add up in. False when there is nothing to take.
fn fill_charge(
    entries: &[CostEntry],
    totals: &mut Vec<(AttributeId, f64)>,
    charge: &mut Rc<EffectDefinition>,
) -> bool {
    totals.clear();
    for entry in entries {
        match totals.iter_mut().find(|total| total.0 == entry.target) {
            Some(total) => total.1 += entry.amount,
            None => totals.push((entry.target, entry.amount)),
        }
    }
    // The charge is one nobody else holds; were it held, what it said would be left alone.
    let effect = Rc::make_mut(charge);
    effect.modifiers.clear();
    effect
        .modifiers
        .extend(
            totals
                .iter()
                .copied()
                .filter(|total| total.1 > 0.0)
                .map(|(attribute, total)| Modifier {
                    attribute: AttributeRef {
                        set: None,
                        attribute,
                    },
                    operation: ModifierOp::Add,
                    magnitude: Magnitude::Scalable(Scalable::flat(-total)),
                    channel: 0,
                    source_requirements: TagQuery::default(),
                    target_requirements: TagQuery::default(),
                }),
        );
    !effect.modifiers.is_empty()
}

/// Nothing an observer would see.
fn is_silent(effect: &EffectDefinition) -> bool {
    is_zero_approx(effect.period)
        && effect.executions.is_empty()
        && effect.cues.is_empty()
        && effect.event_tags.is_empty()
}

/// A charge is instant, silent and only ever takes away a fixed amount, so
/// that it can be undone exactly.
pub(crate) fn is_reversible_charge(effect: &EffectDefinition, level: f64) -> bool {
    effect.policy == DurationPolicy::Instant
        && effect.components.is_empty()
        && is_silent(effect)
        && effect.modifiers.iter().all(|modifier| {
            let Magnitude::Scalable(amount) = &modifier.magnitude else {
                return false;
            };
            let amount = amount.evaluate(level);
            modifier.operation == ModifierOp::Add && amount.is_finite() && amount <= 0.0
        })
}

/// A cooldown grants tags for a while and does nothing else.
pub(crate) fn is_legal_cooldown(effect: &EffectDefinition) -> bool {
    let lasts = match effect.policy {
        DurationPolicy::Duration => effect.duration > 0.0,
        DurationPolicy::TurnBased => effect.turns > 0,
        _ => false,
    };
    lasts
        && effect.modifiers.is_empty()
        && effect.granted_tags().next().is_some()
        && is_silent(effect)
        && effect
            .components
            .iter()
            .all(|component| matches!(component, Component::TargetTags(_)))
}

impl World {
    /// Price `costs` for `entity`, taking nothing, in the buffers of `room`.
    pub(super) fn resolve_costs(
        &mut self,
        entity: EntityId,
        costs: &[Cost],
        level: f64,
        room: &mut PriceRoom,
    ) -> ResolvedCost {
        if !level.is_finite() || self.entity(entity).is_none() {
            return ResolvedCost::refused(CostStatus::InvalidDefinition);
        }
        if self.debug.ignore_costs {
            return ResolvedCost::free();
        }
        if let Err(status) = self.price_costs(entity, costs, level, &mut room.entries) {
            room.entries.clear();
            return ResolvedCost::refused(status);
        }
        let (status, takes) = self.weigh(entity, &room.entries, &mut room.charge);
        ResolvedCost {
            status,
            entries: std::mem::take(&mut room.entries),
            charge: takes.then(|| Rc::clone(&room.charge)),
        }
    }

    /// Whether `costs` can be paid now, for a caller that keeps nothing of the price: the same
    /// pricing and the same judgement, in storage the world lends.
    pub(crate) fn cost_status(
        &mut self,
        entity: EntityId,
        costs: &[Cost],
        level: f64,
    ) -> CostStatus {
        if !level.is_finite() || self.entity(entity).is_none() {
            return CostStatus::InvalidDefinition;
        }
        if self.debug.ignore_costs {
            return CostStatus::Ok;
        }
        let mut entries = crate::world::lend(&mut self.scratch.entries);
        let status = match self.price_costs(entity, costs, level, &mut entries) {
            Err(status) => status,
            Ok(()) => {
                let mut charge = match self.scratch.probes.pop() {
                    Some(spare) => spare,
                    None => empty_charge(),
                };
                let (status, _) = self.weigh(entity, &entries, &mut charge);
                self.scratch.probes.push(charge);
                status
            }
        };
        self.scratch.entries.push(entries);
        status
    }

    /// Every term priced, into `entries`, in the order the costs are authored.
    fn price_costs(
        &self,
        entity: EntityId,
        costs: &[Cost],
        level: f64,
        entries: &mut Vec<CostEntry>,
    ) -> Result<(), CostStatus> {
        entries.clear();
        entries.reserve_exact(costs.len());
        for cost in costs {
            entries.push(self.resolve_one(entity, cost, level)?);
        }
        Ok(())
    }

    /// Put what the entries add up to into `charge` and judge whether it fits. The flag says
    /// whether there is anything to take.
    fn weigh(
        &mut self,
        entity: EntityId,
        entries: &[CostEntry],
        charge: &mut Rc<EffectDefinition>,
    ) -> (CostStatus, bool) {
        let mut totals = crate::world::lend(&mut self.scratch.totals);
        let takes = fill_charge(entries, &mut totals, charge);
        self.scratch.totals.push(totals);
        if takes && !self.can_afford(entity, charge) {
            return (CostStatus::Insufficient, takes);
        }
        (CostStatus::Ok, takes)
    }

    fn resolve_one(
        &self,
        entity: EntityId,
        cost: &Cost,
        level: f64,
    ) -> Result<CostEntry, CostStatus> {
        let fractional = cost.mode != CostMode::Absolute;
        if fractional != cost.reference.is_some() {
            return Err(CostStatus::InvalidDefinition);
        }
        let held = self
            .attributes(entity)
            .ok_or(CostStatus::InvalidDefinition)?;
        if held.base(cost.target).is_none() {
            return Err(CostStatus::TargetNotFound);
        }
        let mut reference_value = 0.0;
        if let Some(reference) = cost.reference {
            let reading = held.read(reference).ok_or(CostStatus::ReferenceNotFound)?;
            reference_value = if cost.mode == CostMode::PercentOfBase {
                reading.base
            } else {
                reading.current
            };
        }
        let authored = cost.amount.evaluate(level);
        Ok(CostEntry {
            target: cost.target,
            mode: cost.mode,
            reference_value,
            authored,
            amount: price(authored, reference_value, fractional)?,
        })
    }

    /// Whether the charge fits, against the current value when the profile
    /// folds channels and against the durable base otherwise.
    fn can_afford(&mut self, entity: EntityId, effect: &Rc<EffectDefinition>) -> bool {
        let mut spec = self.make_spec(Some(entity), effect, 1.0);
        spec.source = None;
        let mut evaluation = self.evaluation();
        let answer = self.evaluate(entity, &spec, 1, None, 0, &mut evaluation);
        let fits = answer.is_ok()
            && self.attributes(entity).is_some_and(|held| {
                let folded = held.profile() == crate::attributes::Profile::ChannelFolded;
                evaluation.writes.iter().all(|write| {
                    if !folded {
                        return write.requested() >= 0.0
                            && is_equal_approx(write.committed(), write.requested());
                    }
                    let spent = write.old_base() - write.requested();
                    spent <= 0.0
                        || held
                            .current(write.attribute())
                            .is_some_and(|current| current >= spent)
                })
            });
        self.recycle_evaluation(evaluation);
        fits
    }
}
