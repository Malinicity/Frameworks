//! Paying a quest: items, effects, tags, abilities and events, whole or not at all.

use crate::ids::RewardId;
use gas_core::effects::EffectDefinition;
use gas_core::identity::EntityId;
use gas_core::signals::{EventData, Origin};
use gas_core::tags::TagId;
use gas_core::world::{AbilityDefinition, World};
use inventory_core::equipment::{Bundle, GrantRefusal, Grants, Kind};
use inventory_core::{Inventory, InventoryError, Need, Offer};
use std::rc::Rc;

/// What one quest pays.
#[derive(Clone)]
pub struct Reward {
    /// Handed in: taken from the inventory.
    pub take: Vec<Need>,
    /// Given to the inventory.
    pub give: Vec<Offer>,
    pub effects: Vec<Rc<EffectDefinition>>,
    pub tags: Vec<TagId>,
    pub abilities: Vec<Rc<AbilityDefinition>>,
    /// Names the source of the abilities.
    pub source: Rc<str>,
    /// Sent to the owner once everything else is paid.
    pub events: Vec<EventData>,
}

/// Why a reward was not paid. Nothing was changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RewardRefusal {
    /// The owner is gone.
    NoOwner,
    /// The inventory cannot take the exchange.
    Inventory(InventoryError),
    /// The owner has no room for the effects, tags or abilities.
    NoRoom,
    /// The core refused a step; what was done was undone.
    Refused,
    /// The reward brings something that cannot be undone if a later step fails.
    InvalidBundle,
    /// A step was refused and something done before it could not be undone.
    RollbackFailed,
    /// The quest names a reward the table does not have.
    Unknown,
}

/// What came of a reward that was paid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Paid {
    /// Events that could not be sent. The reward itself was paid.
    pub events_lost: usize,
}

/// The rewards of a game, by id.
#[derive(Clone, Default)]
pub struct Rewards {
    table: Vec<Reward>,
}

impl Rewards {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, reward: Reward) -> Option<RewardId> {
        let id = u32::try_from(self.table.len()).ok()?;
        self.table.push(reward);
        Some(RewardId(id))
    }

    #[must_use]
    pub fn get(&self, id: RewardId) -> Option<&Reward> {
        self.table.get(usize::try_from(id.0).ok()?)
    }

    /// Pays the reward of `id` to `owner`: checks everything first, then
    /// changes the inventory and the entity, undoing all of it if a step the
    /// check could not foresee is refused.
    pub fn pay(
        &self,
        id: RewardId,
        origin: Origin,
        world: &mut World,
        owner: EntityId,
        inventory: &mut Inventory,
    ) -> Result<Paid, RewardRefusal> {
        let reward = self.get(id).ok_or(RewardRefusal::Unknown)?;
        let bundle = Bundle {
            kind: Kind::Reward,
            source: &reward.source,
            tags: &reward.tags,
            abilities: &reward.abilities,
            effects: &reward.effects,
            by_caller: &[],
        };
        Grants::validate(&bundle).map_err(refusal)?;
        let room = world.room(owner).ok_or(RewardRefusal::NoOwner)?;
        let modifiers: usize = reward
            .effects
            .iter()
            .map(|effect| effect.modifiers.len())
            .sum();
        if room.abilities < reward.abilities.len()
            || room.effects < reward.effects.len()
            || room.modifiers < modifiers
            || room.tags < reward.tags.len()
        {
            return Err(RewardRefusal::NoRoom);
        }
        inventory
            .can_exchange(&reward.take, &reward.give)
            .map_err(RewardRefusal::Inventory)?;
        let backup = inventory.clone();
        inventory
            .exchange(&reward.take, &reward.give)
            .map_err(RewardRefusal::Inventory)?;
        // Paid for good: the receipt is spent here and nothing can undo it later.
        match Grants::bring(world, owner, &bundle) {
            Ok(receipt) => receipt.commit_permanent(),
            Err(failed) => {
                *inventory = backup;
                return Err(refusal(failed));
            }
        }
        let mut events_lost = 0;
        for event in &reward.events {
            let mut event = event.clone();
            event.origin = Some(origin);
            if !world.send_event(owner, event) {
                events_lost += 1;
            }
        }
        Ok(Paid { events_lost })
    }
}

fn refusal(why: GrantRefusal) -> RewardRefusal {
    match why {
        GrantRefusal::InvalidBundle => RewardRefusal::InvalidBundle,
        GrantRefusal::Refused => RewardRefusal::Refused,
        GrantRefusal::RollbackFailed => RewardRefusal::RollbackFailed,
    }
}
