//! Paying and starting cooldowns as one transaction: it all happens, or what
//! happened is undone.

use super::cost::{is_legal_cooldown, is_reversible_charge};
use super::{CommitOutcome, CostStatus, CustomCheck, PreparedCost, ResolvedCost};
use crate::attributes::WriteJournal;
use crate::effects::EffectDefinition;
use crate::identity::{AbilityHandle, ActivationId, EffectHandle};
use crate::tags::TagId;
use crate::world::{Notice, World, lend};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommitStatus {
    #[default]
    Success,
    OwnerMissing,
    AlreadyCommitted,
    InvalidCostDefinition,
    InvalidCooldownDefinition,
    InsufficientResources,
    OnCooldown,
    CooldownApplicationFailed,
    CostApplicationFailed,
    ResourcesChangedDuringCommit,
    ActivationChangedDuringCommit,
    RollbackFailed,
}

#[derive(Debug, Default)]
pub struct CommitResult {
    pub status: CommitStatus,
    pub cost: Option<ResolvedCost>,
    /// The cooldowns it started and that stand.
    pub cooldowns: Vec<EffectHandle>,
    /// Why a cost of the game's own said no.
    pub refused: Option<TagId>,
}

/// What a commit has done so far, and for which run it does it.
struct Transaction {
    handle: AbilityHandle,
    activation: Option<ActivationId>,
    epoch: u64,
    /// Each prepared cost and whether it has to be rolled back.
    prepared: Vec<(Box<dyn PreparedCost>, bool)>,
    journal: WriteJournal,
}

impl World {
    /// Commit for the oldest run of an ability, or for the ability itself when
    /// nothing runs.
    pub fn commit_ability(&mut self, handle: AbilityHandle) -> Rc<CommitResult> {
        let index = self.grant_ref(handle).map(|grant| {
            grant
                .instances
                .iter()
                .enumerate()
                .filter_map(|(index, held)| held.run.as_ref().map(|run| (run.id, index)))
                .min()
                .map_or(0, |oldest| oldest.1)
        });
        match index {
            Some(index) => self.commit_instance(handle, index),
            None => Rc::new(CommitResult {
                status: if self.contains(handle.entity()) {
                    CommitStatus::InvalidCostDefinition
                } else {
                    CommitStatus::OwnerMissing
                },
                ..CommitResult::default()
            }),
        }
    }

    pub(crate) fn instance_of(
        &self,
        handle: AbilityHandle,
        ability: &Rc<dyn super::Ability>,
    ) -> Option<usize> {
        self.grant_ref(handle)?
            .instances
            .iter()
            .position(|held| Rc::ptr_eq(&held.ability, ability))
    }

    pub(crate) fn commit_instance(
        &mut self,
        handle: AbilityHandle,
        index: usize,
    ) -> Rc<CommitResult> {
        let entity = handle.entity();
        let mut result = CommitResult::default();
        let held = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index));
        let Some(instance) = held else {
            result.status = CommitStatus::InvalidCostDefinition;
            return Rc::new(result);
        };
        if instance.committing || instance.ending {
            result.status = CommitStatus::AlreadyCommitted;
            return Rc::new(result);
        }
        instance.committing = true;
        let activation = instance.run.as_ref().map(|run| run.id);
        if instance.committed {
            result.status = CommitStatus::AlreadyCommitted;
        } else {
            self.attempt(handle, activation, &mut result);
        }
        if let Some(instance) = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index))
        {
            instance.committing = false;
            instance.committed |= result.status == CommitStatus::Success;
        }
        let result = Rc::new(result);
        if self.grant_ref(handle).is_some() {
            let told = Rc::clone(&result);
            self.emit(
                entity,
                Notice::AbilityCommitted {
                    handle,
                    activation,
                    result: told,
                },
            );
        }
        if activation.is_some_and(|run| !self.is_activation_current(handle, run)) {
            self.request_reevaluation(entity);
        }
        result
    }

    /// Whether the run the commit was asked for is still the one going.
    fn is_committing(&self, transaction: &Transaction) -> bool {
        let handle = transaction.handle;
        self.entity(handle.entity())
            .is_some_and(|held| held.epoch == transaction.epoch)
            && self.grant_ref(handle).is_some()
            && transaction
                .activation
                .is_none_or(|run| self.is_activation_current(handle, run))
    }

    fn attempt(
        &mut self,
        handle: AbilityHandle,
        activation: Option<ActivationId>,
        result: &mut CommitResult,
    ) {
        let Some(epoch) = self.entity(handle.entity()).map(|held| held.epoch) else {
            result.status = CommitStatus::OwnerMissing;
            return;
        };
        let mut transaction = Transaction {
            handle,
            activation,
            epoch,
            prepared: Vec::new(),
            journal: self.journal(),
        };
        if let Err(status) = self.run_transaction(&mut transaction, result) {
            result.status = status;
            // A refusal before anything happened has nothing to undo.
            if !self.undo(&mut transaction, &result.cooldowns) {
                result.status = CommitStatus::RollbackFailed;
            } else {
                result.cooldowns.clear();
            }
        }
        self.recycle_journal(transaction.journal);
    }

    fn still(&self, transaction: &Transaction) -> Result<(), CommitStatus> {
        if self.is_committing(transaction) {
            Ok(())
        } else {
            Err(CommitStatus::ActivationChangedDuringCommit)
        }
    }

    fn run_transaction(
        &mut self,
        transaction: &mut Transaction,
        result: &mut CommitResult,
    ) -> Result<(), CommitStatus> {
        let handle = transaction.handle;
        let checked = self.check_cost(handle);
        result.refused = checked.refused;
        result.cost = checked.resolved;
        self.still(transaction)?;
        checked.status?;
        let checked = self.check_cooldown(handle);
        self.still(transaction)?;
        checked?;
        self.start_cooldowns(transaction, result)?;
        // The first price was never published: the second is written over it.
        let again = self.check_cost_into(handle, result.cost.take());
        result.cost = again.resolved;
        self.still(transaction)?;
        again
            .status
            .map_err(|_| CommitStatus::ResourcesChangedDuringCommit)?;
        self.pay(transaction, result.cost.as_ref())?;
        self.still(transaction)
    }

    /// Whether the owner can pay what the ability asks, taking nothing.
    pub fn check_cost(&mut self, handle: AbilityHandle) -> CostCheck {
        self.check_cost_into(handle, None)
    }

    fn check_cost_into(&mut self, handle: AbilityHandle, reuse: Option<ResolvedCost>) -> CostCheck {
        let mut check = CostCheck {
            status: Err(CommitStatus::InvalidCostDefinition),
            resolved: None,
            refused: None,
        };
        let Some(grant) = self.grant_ref(handle) else {
            return check;
        };
        let level = grant.level;
        let definition = Rc::clone(&grant.definition);
        if self.debug.ignore_costs {
            check.status = Ok(());
            return check;
        }
        let resolved = self.resolve_costs(handle.entity(), &definition.costs, level, reuse);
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
            .iter()
            .all(|effect| is_legal_cooldown(effect))
        {
            return Err(CommitStatus::InvalidCooldownDefinition);
        }
        if self.gated_by_cooldown(handle) {
            return Err(CommitStatus::OnCooldown);
        }
        Ok(())
    }

    fn start_cooldowns(
        &mut self,
        transaction: &Transaction,
        result: &mut CommitResult,
    ) -> Result<(), CommitStatus> {
        if self.debug.ignore_cooldowns {
            return Ok(());
        }
        let handle = transaction.handle;
        let Some(grant) = self.grant_ref(handle) else {
            return Err(CommitStatus::ActivationChangedDuringCommit);
        };
        let level = grant.level;
        for effect in grant.definition.cooldowns() {
            let entity = handle.entity();
            let started = self.apply(entity, Some(entity), &effect, level).handle;
            result
                .cooldowns
                .push(started.ok_or(CommitStatus::CooldownApplicationFailed)?);
            self.still(transaction)?;
        }
        Ok(())
    }

    fn pay(
        &mut self,
        transaction: &mut Transaction,
        resolved: Option<&ResolvedCost>,
    ) -> Result<(), CommitStatus> {
        if self.debug.ignore_costs {
            return Ok(());
        }
        let handle = transaction.handle;
        let Some(grant) = self.grant_ref(handle) else {
            return Err(CommitStatus::ActivationChangedDuringCommit);
        };
        let level = grant.level;
        let definition = Rc::clone(&grant.definition);
        for custom in &definition.custom_costs {
            let prepared = custom.prepare(self, handle, level);
            let prepared = prepared.ok_or(CommitStatus::CostApplicationFailed)?;
            transaction.prepared.push((prepared, false));
            self.still(transaction)?;
        }
        if let Some(charge) = resolved.and_then(|resolved| resolved.charge.as_ref()) {
            self.charge(transaction, charge, 1.0)?;
        }
        if let Some(effect) = &definition.cost_effect {
            self.charge(transaction, effect, level)?;
        }
        self.pay_custom(transaction)
    }

    /// Apply a charge, keeping what it wrote so that it can be undone.
    fn charge(
        &mut self,
        transaction: &mut Transaction,
        effect: &Rc<EffectDefinition>,
        level: f64,
    ) -> Result<(), CommitStatus> {
        let entity = transaction.handle.entity();
        let mut spec = self.make_spec(Some(entity), effect, level);
        let applied = self.apply_charge(entity, &mut spec, &mut transaction.journal);
        let owned = self
            .attributes(entity)
            .is_some_and(|held| transaction.journal.owns_committed_writes(held));
        if !applied.is_ok() || !owned {
            return Err(CommitStatus::CostApplicationFailed);
        }
        self.still(transaction)
    }

    fn pay_custom(&mut self, transaction: &mut Transaction) -> Result<(), CommitStatus> {
        for index in 0..transaction.prepared.len() {
            self.still(transaction)
                .map_err(|_| CommitStatus::CostApplicationFailed)?;
            let Some(entry) = transaction.prepared.get_mut(index) else {
                break;
            };
            let outcome = entry.0.commit(self);
            entry.1 = outcome != CommitOutcome::RefusedUnchanged;
            if outcome != CommitOutcome::Committed || !self.is_committing(transaction) {
                return Err(CommitStatus::CostApplicationFailed);
            }
        }
        let owned = self
            .attributes(transaction.handle.entity())
            .is_some_and(|held| transaction.journal.owns_committed_writes(held));
        if owned {
            Ok(())
        } else {
            Err(CommitStatus::CostApplicationFailed)
        }
    }

    /// Undo a transaction, the last thing first. True when all of it was.
    fn undo(&mut self, transaction: &mut Transaction, cooldowns: &[EffectHandle]) -> bool {
        let mut restored = true;
        for entry in transaction.prepared.iter_mut().rev() {
            if entry.1 {
                restored &= entry.0.rollback(self);
            }
        }
        let entity = transaction.handle.entity();
        let mut moved = lend(&mut self.scratch.mutations);
        match self.entity_mut(entity) {
            Some(held) => {
                restored &= transaction
                    .journal
                    .compensate(&mut held.attributes, |_, made| {
                        if let Ok(mutation) = made {
                            moved.push(mutation);
                        }
                    });
            }
            None => restored = false,
        }
        self.publish_attributes(entity, moved, None);
        for &cooldown in cooldowns.iter().rev() {
            if self.effect(cooldown).is_some() {
                // It was just seen to be there.
                let _removed = self.remove_effect(cooldown, None);
            }
            restored &= self.effect(cooldown).is_none();
        }
        restored
    }
}

/// What asking whether an ability can be paid for answered.
#[derive(Debug)]
pub struct CostCheck {
    pub status: Result<(), CommitStatus>,
    pub resolved: Option<ResolvedCost>,
    pub refused: Option<TagId>,
}
