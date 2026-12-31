//! A dialogue acting on and reading the other systems, through their own gates.
//!
//! The dialogue names things by the game's numbers (`u32` keys); `Keys` says
//! which tag, ability or item each number is. Every action goes through the
//! call the system offers anyone else, so a dialogue cannot skip a cost, a
//! cooldown or a full bag.

use crate::run::{Action, ReadView};
use gas_core::identity::{AbilityHandle, ActivationId, EntityId};
use gas_core::signals::{CueParams, EventData};
use gas_core::tags::TagId;
use gas_core::world::{ActivationContext, World};

/// What the numbers of a game's dialogues mean.
#[derive(Clone, Default)]
pub struct Keys {
    /// Tags, by key: events, tags held, cues.
    pub tags: Vec<TagId>,
    /// Abilities the owner holds, by key: the definition, never a handle of another.
    pub abilities: Vec<std::rc::Rc<gas_core::world::AbilityDefinition>>,
}

/// Why an action did not happen. Nothing was changed by it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// The key names nothing the game declared, or the system is not there.
    Unmapped,
    /// The core said no (a tag without room, an ability that cannot activate, an entity that is gone).
    Refused,
    #[cfg(feature = "inventory")]
    Inventory(inventory_core::InventoryError),
}

/// The systems a dialogue may act on, for one owner.
pub struct Stage<'a> {
    pub world: &'a mut World,
    pub owner: EntityId,
    pub keys: &'a Keys,
    #[cfg(feature = "inventory")]
    pub inventory: Option<&'a mut inventory_core::Inventory>,
    #[cfg(feature = "quest")]
    pub quests: Option<&'a mut quest_core::QuestLog>,
}

impl Stage<'_> {
    fn tag(&self, key: u32) -> Result<TagId, Refusal> {
        self.keys
            .tags
            .get(usize::try_from(key).map_err(|_| Refusal::Unmapped)?)
            .copied()
            .ok_or(Refusal::Unmapped)
    }

    /// The first grant of the ability at this row, as naming an ability means. A grant that
    /// is not there is refused.
    fn grant(&self, key: u32) -> Result<AbilityHandle, Refusal> {
        let definition = self
            .keys
            .abilities
            .get(usize::try_from(key).map_err(|_| Refusal::Unmapped)?)
            .ok_or(Refusal::Unmapped)?;
        self.world
            .first_grant(self.owner, definition)
            .ok_or(Refusal::Refused)
    }

    /// Activates the ability at `ability` as if an event of the tag at `event`
    /// had come from the owner to `target`, and names the run it started.
    pub fn aim(
        &mut self,
        ability: u32,
        event: u32,
        target: EntityId,
    ) -> Result<ActivationId, Refusal> {
        let handle = self.grant(ability)?;
        if !self.world.contains(target) {
            return Err(Refusal::Refused);
        }
        let mut data = EventData::new(self.tag(event)?);
        data.instigator = Some(self.owner);
        data.target = Some(target);
        let context = self.world.context_from_event(data);
        self.world
            .try_activate(handle, context)
            .map_err(|_| Refusal::Refused)
    }

    /// Runs one action through the system it belongs to.
    pub fn perform(&mut self, action: Action) -> Result<(), Refusal> {
        match action {
            Action::SendEvent(key) => {
                let event = EventData::new(self.tag(key)?);
                self.world
                    .send_event(self.owner, event)
                    .then_some(())
                    .ok_or(Refusal::Refused)
            }
            Action::AddTag(key) => {
                let tag = self.tag(key)?;
                match self.world.add_tag(self.owner, tag) {
                    gas_core::tags::TagChange::Refused | gas_core::tags::TagChange::None => {
                        Err(Refusal::Refused)
                    }
                    _ => Ok(()),
                }
            }
            Action::RemoveTag(key) => {
                let tag = self.tag(key)?;
                match self.world.remove_tag(self.owner, tag) {
                    gas_core::tags::TagChange::None | gas_core::tags::TagChange::Refused => {
                        Err(Refusal::Refused)
                    }
                    _ => Ok(()),
                }
            }
            Action::PlayCue(key) => {
                let params = CueParams::new(self.tag(key)?);
                self.world
                    .execute_cue(self.owner, params)
                    .then_some(())
                    .ok_or(Refusal::Refused)
            }
            Action::ActivateAbility(key) => {
                let handle = self.grant(key)?;
                self.world
                    .try_activate(handle, ActivationContext::default())
                    .map(drop)
                    .map_err(|_| Refusal::Refused)
            }
            other => self.perform_beyond_gas(other),
        }
    }

    #[cfg(not(feature = "inventory"))]
    fn perform_beyond_gas(&mut self, _: Action) -> Result<(), Refusal> {
        Err(Refusal::Unmapped)
    }

    #[cfg(feature = "inventory")]
    fn perform_beyond_gas(&mut self, action: Action) -> Result<(), Refusal> {
        use inventory_core::{ItemProtoId, Need};
        match action {
            Action::GiveItem { key, count } => {
                let bag = self.inventory.as_deref_mut().ok_or(Refusal::Unmapped)?;
                let offer = bag
                    .offer(ItemProtoId(key), count)
                    .ok_or(Refusal::Unmapped)?;
                bag.add_units(offer).map_err(Refusal::Inventory)
            }
            Action::TakeItem { key, count } => {
                let bag = self.inventory.as_deref_mut().ok_or(Refusal::Unmapped)?;
                let need = Need {
                    proto: ItemProtoId(key),
                    count,
                };
                bag.exchange(&[need], &[]).map_err(Refusal::Inventory)
            }
            Action::Trade {
                key,
                count,
                give,
                units,
            } => {
                let bag = self.inventory.as_deref_mut().ok_or(Refusal::Unmapped)?;
                if count == 0 || units == 0 {
                    return Err(Refusal::Refused);
                }
                let need = Need {
                    proto: ItemProtoId(key),
                    count,
                };
                let offer = bag
                    .offer(ItemProtoId(give), units)
                    .ok_or(Refusal::Unmapped)?;
                bag.exchange(&[need], &[offer]).map_err(Refusal::Inventory)
            }
            #[cfg(feature = "quest")]
            Action::StartQuest(key) => {
                let log = self.quests.as_deref_mut().ok_or(Refusal::Unmapped)?;
                log.accept(quest_core::QuestId(key))
                    .map_err(|_| Refusal::Refused)
            }
            #[cfg(feature = "quest")]
            Action::QuestEvent(key) => {
                let log = self.quests.as_deref_mut().ok_or(Refusal::Unmapped)?;
                log.hear(quest_core::EventKey(key), 1);
                Ok(())
            }
            _ => Err(Refusal::Unmapped),
        }
    }
}

/// What a dialogue may read of one owner.
pub struct Reads<'a> {
    pub world: &'a World,
    pub owner: EntityId,
    pub keys: &'a Keys,
    #[cfg(feature = "inventory")]
    pub inventory: Option<&'a inventory_core::Inventory>,
    #[cfg(feature = "quest")]
    pub quests: Option<&'a quest_core::QuestLog>,
}

impl ReadView for Reads<'_> {
    fn has_tag(&self, key: u32) -> bool {
        let Some(tag) = usize::try_from(key)
            .ok()
            .and_then(|at| self.keys.tags.get(at))
        else {
            return false;
        };
        self.world
            .tags(self.owner)
            .is_some_and(|held| held.count(*tag) > 0)
    }

    #[cfg(feature = "inventory")]
    fn item_count(&self, key: u32) -> i64 {
        let Some(bag) = self.inventory else {
            return 0;
        };
        i64::from(bag.count_of(inventory_core::ItemProtoId(key)))
    }

    #[cfg(not(feature = "inventory"))]
    fn item_count(&self, _: u32) -> i64 {
        0
    }

    fn attribute(&self, key: u32) -> f64 {
        let Ok(number) = u16::try_from(key) else {
            return 0.0;
        };
        let value = self
            .world
            .attributes(self.owner)
            .and_then(|held| held.current(gas_core::identity::AttributeId::new(number)));
        let Some(value) = value else {
            return 0.0;
        };
        value
    }

    #[cfg(feature = "quest")]
    fn quest_state(&self, key: u32) -> u8 {
        let Some(log) = self.quests else {
            return 0;
        };
        log.state(quest_core::QuestId(key))
            .map_or(0, |state| state as u8)
    }

    #[cfg(not(feature = "quest"))]
    fn quest_state(&self, _: u32) -> u8 {
        0
    }

    #[cfg(feature = "quest")]
    fn quest_ready(&self, key: u32) -> bool {
        let Some(log) = self.quests else {
            return false;
        };
        let quest = quest_core::QuestId(key);
        // A quest turned in keeps its objectives done, and is not ready again.
        log.state(quest) == Some(quest_core::QuestState::Active) && log.ready(quest)
    }

    #[cfg(not(feature = "quest"))]
    fn quest_ready(&self, _: u32) -> bool {
        false
    }
}
