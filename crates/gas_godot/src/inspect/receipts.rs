//! What the world answered of late, as it told the node of each ability
//! system: the newest of each, and how many there were.

use crate::debug::pages::answered;
use gas_core::identity::{AbilityHandle, ActivationId, AttributeId, EntityId};
use gas_core::library::Library;
use gas_core::world::{CancelReason, CommitStatus, Notice, World};
use std::collections::{HashMap, VecDeque};

/// The most receipts kept of one ability system.
const KEPT: usize = 32;

#[derive(Default)]
struct Log {
    /// Oldest first.
    rows: VecDeque<[String; 3]>,
    total: u64,
}

#[derive(Default)]
pub(super) struct Receipts {
    logs: HashMap<EntityId, Log>,
}

fn ability(world: &World, handle: AbilityHandle) -> String {
    match world.ability(handle) {
        Some(found) => found.definition.name.clone(),
        None => ["#", &handle.number().to_string()].concat(),
    }
}

fn run(activation: ActivationId) -> String {
    ["run ", &activation.value().to_string()].concat()
}

fn attribute(library: Option<&Library>, id: AttributeId) -> String {
    let found = library.and_then(|library| {
        let mut named = library.catalog().attributes();
        named.find(|(_, held)| *held == id)
    });
    found.map_or_else(|| id.value().to_string(), |(name, _)| name.to_string())
}

fn committed(status: CommitStatus) -> &'static str {
    match status {
        CommitStatus::Success => "paid",
        CommitStatus::OwnerMissing => "OWNER_MISSING",
        CommitStatus::AlreadyCommitted => "ALREADY_COMMITTED",
        CommitStatus::InvalidCostDefinition => "INVALID_COST",
        CommitStatus::InvalidCooldownDefinition => "INVALID_COOLDOWN",
        CommitStatus::InsufficientResources => "INSUFFICIENT_RESOURCES",
        CommitStatus::OnCooldown => "ON_COOLDOWN",
        CommitStatus::CooldownApplicationFailed => "COOLDOWN_FAILED",
        CommitStatus::CostApplicationFailed => "COST_FAILED",
        CommitStatus::ResourcesChangedDuringCommit => "RESOURCES_CHANGED",
        CommitStatus::ActivationChangedDuringCommit => "ACTIVATION_CHANGED",
        CommitStatus::RollbackFailed => "ROLLBACK_FAILED",
        CommitStatus::CapacityExceeded => "CAPACITY_EXCEEDED",
    }
}

fn ended(reason: CancelReason) -> &'static str {
    match reason {
        CancelReason::None => "",
        CancelReason::Ended => "ended",
        CancelReason::Aborted => "aborted",
        CancelReason::Removed => "removed",
        CancelReason::Cleanup => "cleanup",
        CancelReason::CancelledByTag => "cancelled by a tag",
        CancelReason::Manual => "asked",
    }
}

/// What a notice is a receipt of: what happened, to what and with what answer.
fn said(world: &World, library: Option<&Library>, notice: &Notice) -> Option<[String; 3]> {
    let effect = |name: Option<&str>| name.map_or_else(String::new, str::to_owned);
    let row = |what: &str, of: String, detail: String| Some([String::from(what), of, detail]);
    match notice {
        Notice::AbilityGranted(handle) => row("granted", ability(world, *handle), String::new()),
        Notice::AbilityActivated { handle, activation } => {
            row("activated", ability(world, *handle), run(*activation))
        }
        Notice::ActivationFailed { handle, error } => {
            let why = String::from(answered(Err(*error)));
            row("activation refused", ability(world, *handle), why)
        }
        Notice::AbilityCommitted { handle, result, .. } => {
            let why = String::from(committed(result.status));
            row("commit", ability(world, *handle), why)
        }
        Notice::AbilityEnded {
            handle,
            activation,
            cancelled,
            reason,
        } => {
            let what = if *cancelled { "cancelled" } else { "ended" };
            let mut detail = run(*activation);
            if *cancelled {
                detail.push_str(", ");
                detail.push_str(ended(*reason));
            }
            row(what, ability(world, *handle), detail)
        }
        Notice::Received { spec, .. } => {
            let name = library.and_then(|held| held.effect_name(&spec.definition));
            row("effect received", effect(name), String::new())
        }
        Notice::EffectRemoved { spec, stacks, .. } => {
            let name = library.and_then(|held| held.effect_name(&spec.definition));
            let detail = [&stacks.to_string(), " stacks"].concat();
            row("effect removed", effect(name), detail)
        }
        Notice::Refused(refusal) => {
            let of = refusal
                .attribute
                .map_or_else(String::new, |id| attribute(library, id));
            row("effect refused", of, String::new())
        }
        _ => None,
    }
}

impl Receipts {
    pub fn heard(
        &mut self,
        world: &World,
        library: Option<&Library>,
        entity: EntityId,
        notice: &Notice,
    ) {
        let Some(found) = said(world, library, notice) else {
            return;
        };
        let log = self.logs.entry(entity).or_default();
        if log.rows.len() == KEPT {
            log.rows.pop_front();
        }
        log.rows.push_back(found);
        log.total += 1;
    }

    /// How many `entity` was told of, and the newest kept, newest first.
    pub fn of(&self, entity: EntityId) -> (u64, Vec<Vec<String>>) {
        let Some(log) = self.logs.get(&entity) else {
            return (0, Vec::new());
        };
        let rows = log.rows.iter().rev().map(|row| row.to_vec());
        (log.total, rows.collect())
    }

    /// Forget those of the ability systems that `there` is false of.
    pub fn keep(&mut self, there: impl Fn(EntityId) -> bool) {
        self.logs.retain(|entity, _| there(*entity));
    }

    pub fn clear(&mut self) {
        self.logs.clear();
    }
}
