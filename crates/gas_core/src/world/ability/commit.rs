//! Paying and starting cooldowns as one transaction: it all happens, or what
//! happened is undone.

use super::answers::{ChargeSpecs, PriceRoom};
use super::{CommitOutcome, CustomCost, PreparedCost, ResolvedCost};
use crate::attributes::WriteJournal;
use crate::effects::{EffectDefinition, EffectSpec};
use crate::identity::{AbilityHandle, ActivationId, EffectHandle, EntityId};
use crate::tags::TagId;
use crate::world::{Notice, World, lend};
use std::rc::{Rc, Weak};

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
    /// Every receipt, price or cooldown the world keeps room for is held. Nothing was paid.
    CapacityExceeded,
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
    prepared: Vec<Prepared>,
    journal: WriteJournal,
}

/// A cost of the game's own that a commit has prepared.
pub(crate) struct Prepared {
    cost: Box<dyn PreparedCost>,
    /// Whether it has to be rolled back.
    paid: bool,
    by: Weak<dyn CustomCost>,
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

    /// The receipt is written in room of the world. While `Limits::receipts` of them are held,
    /// the commit is refused before anything is judged or paid.
    pub(crate) fn commit_instance(
        &mut self,
        handle: AbilityHandle,
        index: usize,
    ) -> Rc<CommitResult> {
        let answers = &mut self.answers;
        let Some(mut slot) = answers.receipts.take(&answers.blank) else {
            let activation = self
                .grant_ref(handle)
                .and_then(|grant| grant.instances.get(index))
                .and_then(|instance| instance.run.as_ref().map(|run| run.id));
            return self.tell_commit(handle, activation, self.answers.receipts.refusal());
        };
        let Some(result) = Rc::get_mut(&mut slot.answer) else {
            return self.answers.receipts.refusal();
        };
        let held = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index));
        let Some(instance) = held else {
            result.status = CommitStatus::InvalidCostDefinition;
            let told = Rc::clone(&slot.answer);
            self.answers.receipts.put(slot);
            return told;
        };
        if instance.committing || instance.ending {
            result.status = CommitStatus::AlreadyCommitted;
            let told = Rc::clone(&slot.answer);
            self.answers.receipts.put(slot);
            return told;
        }
        instance.committing = true;
        let activation = instance.run.as_ref().map(|run| run.id);
        if instance.committed {
            result.status = CommitStatus::AlreadyCommitted;
        } else {
            self.attempt(handle, activation, result, &mut slot.room, &mut slot.extra);
        }
        if let Some(instance) = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index))
        {
            instance.committing = false;
            instance.committed |= result.status == CommitStatus::Success;
        }
        let told = Rc::clone(&slot.answer);
        self.answers.receipts.put(slot);
        self.tell_commit(handle, activation, told)
    }

    /// Tell the owner what the commit answered.
    fn tell_commit(
        &mut self,
        handle: AbilityHandle,
        activation: Option<ActivationId>,
        result: Rc<CommitResult>,
    ) -> Rc<CommitResult> {
        let entity = handle.entity();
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
        room: &mut PriceRoom,
        specs: &mut ChargeSpecs,
    ) {
        let Some(epoch) = self.entity(handle.entity()).map(|held| held.epoch) else {
            result.status = CommitStatus::OwnerMissing;
            return;
        };
        let mut transaction = Transaction {
            handle,
            activation,
            epoch,
            prepared: lend(&mut self.scratch.prepared),
            journal: self.journal(),
        };
        if let Err(status) = self.run_transaction(&mut transaction, result, room, specs) {
            result.status = status;
            // A refusal before anything happened has nothing to undo.
            if !self.undo(&mut transaction, &result.cooldowns) {
                result.status = CommitStatus::RollbackFailed;
            } else {
                result.cooldowns.clear();
            }
        }
        self.recycle_journal(transaction.journal);
        for mut prepared in transaction.prepared.drain(..) {
            if prepared.cost.settle() {
                self.answers.put_settled(prepared.by, prepared.cost);
            }
        }
        self.scratch.prepared.push(transaction.prepared);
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
        room: &mut PriceRoom,
        specs: &mut ChargeSpecs,
    ) -> Result<(), CommitStatus> {
        let handle = transaction.handle;
        let checked = self.judge_cost(handle, room);
        result.refused = checked.refused;
        result.cost = checked.resolved;
        self.still(transaction)?;
        checked.status?;
        let checked = self.check_cooldown(handle);
        self.still(transaction)?;
        checked?;
        // Nothing starts and nothing is paid without room for every cooldown.
        if !self.has_cooldown_room(handle) {
            return Err(CommitStatus::CapacityExceeded);
        }
        self.start_cooldowns(transaction, result)?;
        // The first price was never published: the second is written over it.
        if let Some(first) = result.cost.take() {
            room.take_back(first);
        }
        let again = self.judge_cost(handle, room);
        result.cost = again.resolved;
        self.still(transaction)?;
        again
            .status
            .map_err(|_| CommitStatus::ResourcesChangedDuringCommit)?;
        self.pay(transaction, result.cost.as_ref(), specs)?;
        self.still(transaction)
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
        let definition = Rc::clone(&grant.definition);
        for effect in definition.cooldowns() {
            let started = self.start_cooldown(handle.entity(), effect, level)?;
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
        [priced, authored]: &mut ChargeSpecs,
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
            let spare = self.answers.take_settled(custom);
            let prepared = custom.prepare_in(self, handle, level, spare);
            let cost = prepared.ok_or(CommitStatus::CostApplicationFailed)?;
            transaction.prepared.push(Prepared {
                cost,
                paid: false,
                by: Rc::downgrade(custom),
            });
            self.still(transaction)?;
        }
        if let Some(charge) = resolved.and_then(|resolved| resolved.charge.as_ref()) {
            self.charge(transaction, charge, 1.0, priced)?;
        }
        if let Some(effect) = &definition.cost_effect {
            self.charge(transaction, effect, level, authored)?;
        }
        self.pay_custom(transaction)
    }

    /// Apply a charge, keeping what it wrote so that it can be undone.
    fn charge(
        &mut self,
        transaction: &mut Transaction,
        effect: &Rc<EffectDefinition>,
        level: f64,
        room: &mut Rc<EffectSpec>,
    ) -> Result<(), CommitStatus> {
        let entity = transaction.handle.entity();
        let mut spec = self.make_spec(Some(entity), effect, level);
        spec.source_tags = Some(self.tags_in(entity, room));
        let applied = self.apply_reusing(entity, spec, Some(&mut transaction.journal), room);
        let owned = self
            .attributes(entity)
            .is_some_and(|held| transaction.journal.owns_committed_writes(held));
        if !applied.is_ok() || !owned {
            return Err(CommitStatus::CostApplicationFailed);
        }
        self.still(transaction)
    }

    /// The tags of `entity`, in the list the spec of an earlier charge left in `room`.
    pub(super) fn tags_in(&self, entity: EntityId, room: &mut Rc<EffectSpec>) -> Rc<Vec<TagId>> {
        let left = Rc::get_mut(room).and_then(|spec| spec.source_tags.take());
        let mut list = match left {
            Some(left) => left,
            None => Rc::new(Vec::new()),
        };
        // A list a copy of that spec still reads is left to it.
        let tags = Rc::make_mut(&mut list);
        tags.clear();
        if let Some(held) = self.entity(entity) {
            tags.extend(held.tags.tags().map(|(tag, _)| tag));
        }
        list
    }

    fn pay_custom(&mut self, transaction: &mut Transaction) -> Result<(), CommitStatus> {
        for index in 0..transaction.prepared.len() {
            self.still(transaction)
                .map_err(|_| CommitStatus::CostApplicationFailed)?;
            let Some(entry) = transaction.prepared.get_mut(index) else {
                break;
            };
            let outcome = entry.cost.commit(self);
            entry.paid = outcome != CommitOutcome::RefusedUnchanged;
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
            if entry.paid {
                restored &= entry.cost.rollback(self);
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
