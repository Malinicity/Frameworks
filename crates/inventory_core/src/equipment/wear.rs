//! Equip, unequip and use, each whole or not at all.

use super::grants::{Bundle, GrantRefusal, Grants, Kind};
use super::kit::{Consume, Kits};
use crate::error::InventoryError;
use crate::ids::{ItemId, SlotId, SlotSet};
use crate::inventory::{Inventory, Item, Offer};
use gas_core::identity::EntityId;
use gas_core::signals::EventData;
use gas_core::world::{
    ActivationContext, Derived, GrantOptions, GrantSource, RemovalPolicy, World,
};

/// Why an equipment operation was refused. The inventory and the entity are as they were.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipError {
    Inventory(InventoryError),
    /// The owner is gone.
    NoOwner,
    /// The prototype has no slots, or the item is a stack of several.
    NotEquippable,
    /// The slots named are not allowed, or not as many as the item fills.
    BadSlots,
    /// One of the slots is already filled.
    SlotTaken,
    /// The owner does not hold the tags the item asks for.
    Requirement,
    /// The owner has no room for what the item brings.
    NoRoom,
    /// The core refused one of the steps; what was done was undone.
    Refused,
    /// The kit of the item cannot be worn and taken away again.
    InvalidKit,
    /// Something that was added could not be taken away: the entity must be looked at.
    RollbackFailed,
    /// What the item brought could not all be taken away; it stays worn.
    Stuck,
    /// A saved bag cannot be put on without leaving what is worn now; nothing was changed.
    RestoreConflict,
    /// Nothing is worn in that slot.
    NothingWorn,
    /// The item has no use.
    NotConsumable,
}

impl From<InventoryError> for EquipError {
    fn from(error: InventoryError) -> Self {
        Self::Inventory(error)
    }
}

/// An item in its slots.
#[derive(Debug)]
pub struct Worn {
    pub slots: SlotSet,
    pub item: Item,
    pub(super) receipt: Grants,
}

/// What one entity wears.
#[derive(Debug)]
pub struct Equipment {
    pub(super) owner: EntityId,
    pub(super) worn: Vec<Worn>,
    /// Receipts of what a removal could not take away: they stay until it can.
    pub(super) orphans: Vec<Grants>,
}

impl Equipment {
    #[must_use]
    pub fn new(owner: EntityId) -> Self {
        Self {
            owner,
            worn: Vec::new(),
            orphans: Vec::new(),
        }
    }

    #[must_use]
    pub fn owner(&self) -> EntityId {
        self.owner
    }

    /// Name what the worn items put on the owner, so that a save leaves it out: restoring the
    /// bag brings it again.
    pub fn derived(&self, world: &World, into: &mut Derived) {
        let worn = self.worn.iter().map(|worn| &worn.receipt);
        for receipt in worn.chain(&self.orphans) {
            receipt.report(world, into);
        }
    }

    /// The item worn in a slot, if any.
    #[must_use]
    pub fn worn_in(&self, slot: SlotId) -> Option<&Worn> {
        self.worn.iter().find(|worn| worn.slots.contains(slot))
    }

    pub(super) fn taken(&self) -> SlotSet {
        self.worn
            .iter()
            .fold(SlotSet::default(), |all, worn| all.union(worn.slots))
    }

    /// Wears an item of the inventory in `slots`.
    pub fn equip(
        &mut self,
        world: &mut World,
        inventory: &mut Inventory,
        item: ItemId,
        slots: SlotSet,
        kits: &Kits,
    ) -> Result<(), EquipError> {
        let held = *inventory.get(item).ok_or(InventoryError::NoSuchItem)?;
        let proto = inventory
            .catalog()
            .get(held.proto)
            .ok_or(InventoryError::NoSuchPrototype)?;
        let (allowed, fills) = (proto.slots, u32::from(proto.fills));
        if allowed.is_empty() || held.count != 1 {
            return Err(EquipError::NotEquippable);
        }
        if slots.bits() & !allowed.bits() != 0 || slots.bits().count_ones() != fills {
            return Err(EquipError::BadSlots);
        }
        if self.taken().overlaps(slots) {
            return Err(EquipError::SlotTaken);
        }
        let receipt = self.prepare(world, kits, &held)?;
        if let Err(error) = inventory.remove(item) {
            // The receipt is spent here: the item stays in the bag and brings nothing.
            return Err(match receipt.undo(world) {
                Ok(()) => EquipError::Inventory(error),
                Err(_) => EquipError::RollbackFailed,
            });
        }
        self.worn.push(Worn {
            slots,
            item: held,
            receipt,
        });
        Ok(())
    }

    /// What wearing `held` would bring, brought: the requirements are met, the owner has room,
    /// and the core accepted every step. Nothing stays if it did not.
    pub(super) fn prepare(
        &self,
        world: &mut World,
        kits: &Kits,
        held: &Item,
    ) -> Result<Grants, EquipError> {
        let receipt = match kits.get(held.proto) {
            Some(kit) => {
                let room = world.room(self.owner).ok_or(EquipError::NoOwner)?;
                let counts = world.tags(self.owner).ok_or(EquipError::NoOwner)?;
                if !kit.requirement.matches(counts) {
                    return Err(EquipError::Requirement);
                }
                let modifiers: usize = kit
                    .effects
                    .iter()
                    .map(|effect| effect.modifiers.len())
                    .sum();
                if room.abilities < kit.abilities.len()
                    || room.effects < kit.effects.len()
                    || room.modifiers < modifiers
                    || room.tags < kit.tags.len()
                {
                    return Err(EquipError::NoRoom);
                }
                {
                    let by_caller: Vec<_> = kit
                        .state_tags
                        .iter()
                        .zip(held.state)
                        .map(|(tag, value)| (*tag, value as f64))
                        .collect();
                    let bundle = Bundle {
                        kind: Kind::Worn,
                        source: &kit.source,
                        tags: &kit.tags,
                        abilities: &kit.abilities,
                        effects: &kit.effects,
                        by_caller: &by_caller,
                    };
                    Grants::bring(world, self.owner, &bundle).map_err(|refusal| match refusal {
                        GrantRefusal::InvalidBundle => EquipError::InvalidKit,
                        GrantRefusal::Refused => EquipError::Refused,
                        GrantRefusal::RollbackFailed => EquipError::RollbackFailed,
                    })?
                }
            }
            None => Grants::none(self.owner),
        };
        Ok(receipt)
    }

    /// Takes off what fills `slot` and puts it back in the inventory.
    pub fn unequip(
        &mut self,
        world: &mut World,
        inventory: &mut Inventory,
        slot: SlotId,
    ) -> Result<(), EquipError> {
        let at = self
            .worn
            .iter()
            .position(|worn| worn.slots.contains(slot))
            .ok_or(EquipError::NothingWorn)?;
        let item = self.worn.get(at).ok_or(EquipError::NothingWorn)?.item;
        let offer = Offer {
            proto: item.proto,
            count: item.count,
            state: item.state,
        };
        if inventory.space_for(&offer)? < item.count {
            return Err(EquipError::Inventory(InventoryError::NoRoom));
        }
        // The contribution goes first: the item is free again only once it is gone.
        let worn = self.worn.remove(at);
        if let Err(stuck) = worn.receipt.undo(world) {
            self.worn.insert(
                at,
                Worn {
                    receipt: stuck.into_remaining(),
                    ..worn
                },
            );
            return Err(EquipError::Stuck);
        }
        inventory.add_units(offer)?;
        Ok(())
    }

    /// Uses an item on its owner: applies its effect or runs its ability, and
    /// takes one unit only if the core accepted.
    pub fn consume(
        &mut self,
        world: &mut World,
        inventory: &mut Inventory,
        item: ItemId,
        kits: &Kits,
    ) -> Result<(), EquipError> {
        self.use_up(world, inventory, item, kits, None)
    }

    /// As [`Self::consume`], about another entity: the item's effect is applied
    /// to the target of `event`, and its ability is activated with that event.
    /// Refused, with the item kept, when the event names no target that is there.
    pub fn consume_about(
        &mut self,
        world: &mut World,
        inventory: &mut Inventory,
        item: ItemId,
        kits: &Kits,
        event: EventData,
    ) -> Result<(), EquipError> {
        self.use_up(world, inventory, item, kits, Some(event))
    }

    fn use_up(
        &mut self,
        world: &mut World,
        inventory: &mut Inventory,
        item: ItemId,
        kits: &Kits,
        event: Option<EventData>,
    ) -> Result<(), EquipError> {
        let held = *inventory.get(item).ok_or(InventoryError::NoSuchItem)?;
        let kit = kits.get(held.proto).ok_or(EquipError::NotConsumable)?;
        let how = kit.consume.as_ref().ok_or(EquipError::NotConsumable)?;
        world.room(self.owner).ok_or(EquipError::NoOwner)?;
        let on = match &event {
            Some(event) => event
                .target
                .filter(|&target| world.contains(target))
                .ok_or(EquipError::Refused)?,
            None => self.owner,
        };
        match how {
            Consume::Effect(definition) => {
                let mut spec = world.make_spec(Some(self.owner), definition, 1.0);
                if !world.apply_spec(on, &mut spec).is_ok() {
                    return Err(EquipError::Refused);
                }
            }
            Consume::Ability(definition) => {
                let options = GrantOptions {
                    source: Some(GrantSource::Named(kit.source.clone())),
                    ..GrantOptions::default()
                };
                let handle = world
                    .grant(self.owner, definition, options)
                    .map_err(|_| EquipError::Refused)?;
                let context = match event {
                    Some(mut event) => {
                        event.instigator = event.instigator.or(Some(self.owner));
                        world.context_from_event(event)
                    }
                    None => ActivationContext::default(),
                };
                if world.try_activate(handle, context).is_err() {
                    let _ = world.remove_ability(handle, RemovalPolicy::CancelImmediately);
                    return Err(EquipError::Refused);
                }
                let _ = world.remove_ability(handle, RemovalPolicy::AfterActiveEnd);
            }
        }
        inventory.take(item, 1)?;
        Ok(())
    }
}
