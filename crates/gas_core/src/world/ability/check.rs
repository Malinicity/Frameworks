//! Asking whether an ability can be paid for now, taking nothing.

use super::answers::PriceRoom;
use super::cost::{is_legal_cooldown, is_reversible_charge};
use super::{CommitStatus, CostStatus, CustomCheck, ResolvedCost};
use crate::identity::AbilityHandle;
use crate::tags::TagId;
use crate::world::World;
use std::rc::Rc;

/// What asking whether an ability can be paid for answered.
#[derive(Debug)]
pub struct CostCheck {
    pub status: Result<(), CommitStatus>,
    pub resolved: Option<ResolvedCost>,
    pub refused: Option<TagId>,
}

impl CostCheck {
    fn invalid() -> Self {
        Self {
            status: Err(CommitStatus::InvalidCostDefinition),
            resolved: None,
            refused: None,
        }
    }
}

impl World {
    /// Whether the owner can pay what the ability asks, taking nothing. The answer is written in
    /// room of the world: while `Limits::receipts` of them are held, this answers
    /// `CommitStatus::CapacityExceeded`.
    pub fn check_cost(&mut self, handle: AbilityHandle) -> Rc<CostCheck> {
        if self.grant_ref(handle).is_none() {
            return Rc::new(CostCheck::invalid());
        }
        let answers = &mut self.answers;
        let Some(mut slot) = answers.checks.take(&answers.blank) else {
            return answers.checks.refusal();
        };
        let Some(answer) = Rc::get_mut(&mut slot.answer) else {
            return self.answers.checks.refusal();
        };
        *answer = self.judge_cost(handle, &mut slot.room);
        let told = Rc::clone(&slot.answer);
        self.answers.checks.put(slot);
        told
    }

    /// The check of `check_cost`, pricing into `room`.
    pub(super) fn judge_cost(&mut self, handle: AbilityHandle, room: &mut PriceRoom) -> CostCheck {
        let mut check = CostCheck::invalid();
        let Some(grant) = self.grant_ref(handle) else {
            return check;
        };
        let level = grant.level;
        let definition = Rc::clone(&grant.definition);
        if self.debug.ignore_costs {
            check.status = Ok(());
            return check;
        }
        let resolved = self.resolve_costs(handle.entity(), &definition.costs, level, room);
        let status = resolved.status;
        let reversible = resolved
            .charge
            .as_ref()
            .is_none_or(|charge| is_reversible_charge(charge, 1.0))
            && definition
                .cost_effect
                .as_ref()
                .is_none_or(|effect| is_reversible_charge(effect, level));
        check.resolved = Some(resolved);
        if !matches!(status, CostStatus::Ok | CostStatus::Insufficient) || !reversible {
            return check;
        }
        for custom in &definition.custom_costs {
            let answer = custom.check(self, handle, level);
            if self.grant_ref(handle).is_none() {
                return check;
            }
            if let CustomCheck::Refused(reason) = answer {
                check.refused = reason;
                check.status = Err(CommitStatus::InsufficientResources);
                return check;
            }
        }
        check.status = if status == CostStatus::Insufficient {
            Err(CommitStatus::InsufficientResources)
        } else {
            Ok(())
        };
        check
    }

    /// Whether the cooldown is legal and over.
    pub fn check_cooldown(&self, handle: AbilityHandle) -> Result<(), CommitStatus> {
        let grant = self
            .grant_ref(handle)
            .ok_or(CommitStatus::InvalidCooldownDefinition)?;
        if !grant
            .definition
            .cooldowns()
            .all(|effect| is_legal_cooldown(effect))
        {
            return Err(CommitStatus::InvalidCooldownDefinition);
        }
        if self.gated_by_cooldown(handle) {
            return Err(CommitStatus::OnCooldown);
        }
        Ok(())
    }
}
