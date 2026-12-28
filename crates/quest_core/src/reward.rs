//! Paying a quest: items, effects, tags, abilities and events, whole or not at all. A quest
//! that neither counts nor moves items needs no inventory.

use crate::book::{Book, Failure, Goal};
use crate::ids::{LevelKey, QuestId, RewardId};
use crate::log::{QuestLog, QuestState};
use gas_core::effects::EffectDefinition;
use gas_core::identity::EntityId;
use gas_core::signals::{EventData, Origin};
use gas_core::tags::TagId;
use gas_core::world::{AbilityDefinition, World};
use inventory_core::equipment::{Bundle, GrantRefusal, Grants, Kind};
use inventory_core::{Inventory, InventoryError, ItemProtoId, Need, Offer};
use std::rc::Rc;
use stock::Moved;

mod stock;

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

impl Reward {
    /// Whether paying it takes or gives items.
    #[must_use]
    pub fn moves_items(&self) -> bool {
        !self.take.is_empty() || !self.give.is_empty()
    }
}

/// Why a reward was not paid. Nothing was changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RewardRefusal {
    /// The owner is gone.
    NoOwner,
    /// The inventory cannot take the exchange.
    Inventory(InventoryError),
    /// The reward takes or gives items and there is no inventory.
    NoInventory,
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

    /// Whether `quest` asks for items or pays in them: it counts one of the `followed`
    /// levels, those that follow an inventory, or its reward moves items.
    #[must_use]
    pub fn needs_inventory(
        &self,
        book: &Book,
        followed: &[(ItemProtoId, LevelKey)],
        quest: QuestId,
    ) -> bool {
        let Some(def) = book.get(quest) else {
            return false;
        };
        let counts = |key: LevelKey| followed.iter().any(|(_, held)| *held == key);
        def.objectives
            .iter()
            .any(|held| matches!(held.goal, Goal::Level { key, .. } if counts(key)))
            || def
                .fail_when
                .iter()
                .any(|held| matches!(held, Failure::Level { key, .. } if counts(*key)))
            || def
                .reward
                .and_then(|id| self.get(id))
                .is_some_and(Reward::moves_items)
    }

    /// Whether a log taken from a save stands with no inventory to read: nothing in it was
    /// counted from one and no quest under way needs one.
    #[must_use]
    pub fn stands_without_inventory(
        &self,
        log: &QuestLog,
        followed: &[(ItemProtoId, LevelKey)],
    ) -> bool {
        followed.iter().all(|(_, key)| log.level(*key) == 0)
            && log
                .quests_in(QuestState::Active)
                .all(|quest| !self.needs_inventory(log.book(), followed, quest))
    }

    /// Pays the reward of `id` to `owner`: checks everything first, then
    /// changes the inventory and the entity, undoing all of it if a step the
    /// check could not foresee is refused. A reward that moves no items needs
    /// no inventory.
    pub fn pay(
        &self,
        id: RewardId,
        origin: Origin,
        world: &mut World,
        owner: EntityId,
        inventory: Option<&mut Inventory>,
    ) -> Result<Paid, RewardRefusal> {
        self.pay_from(id, origin, world, owner, inventory, &mut [])
    }

    /// As `pay`, with `others` to take from: what is asked comes out of `inventory`
    /// first, then out of each of the others in order. What is given goes into
    /// `inventory`. A refusal leaves every one of them as it was.
    pub fn pay_from(
        &self,
        id: RewardId,
        origin: Origin,
        world: &mut World,
        owner: EntityId,
        inventory: Option<&mut Inventory>,
        others: &mut [Inventory],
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
        let items = match inventory {
            _ if !reward.moves_items() => None,
            None => return Err(RewardRefusal::NoInventory),
            Some(inventory) => Some(
                Moved::items(inventory, others, &reward.take, &reward.give)
                    .map_err(RewardRefusal::Inventory)?,
            ),
        };
        // Paid for good: the receipt is spent here and nothing can undo it later.
        match Grants::bring(world, owner, &bundle) {
            Ok(receipt) => receipt.commit_permanent(),
            Err(failed) => {
                if let Some(moved) = items {
                    moved.undo();
                }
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
