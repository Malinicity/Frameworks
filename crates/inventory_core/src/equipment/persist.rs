//! The bag and what is worn, saved and restored together: a worn item is not in the bag, so a
//! record of the bag alone would lose it.

use super::grants::Grants;
use super::kit::Kits;
use super::wear::{EquipError, Equipment, Worn};
use crate::catalog::MAX_STATE;
use crate::error::InventoryError;
use crate::ids::{ItemProtoId, SlotId, SlotSet};
use crate::inventory::{Inventory, Item};
use gas_core::tags::TagId;
use gas_core::world::World;
use snapshot::{Reader, SnapshotError, Writer};

const KIND: u32 = u32::from_le_bytes(*b"BAG2");
const VERSION: u16 = 2;

fn refused(_: SnapshotError) -> InventoryError {
    InventoryError::BadRecord
}

fn limit(inventory: &Inventory) -> usize {
    64 + Inventory::snapshot_limit(inventory.rules())
        + usize::from(SlotId::COUNT) * (8 + 4 + 1 + 8 * MAX_STATE)
}

impl Equipment {
    /// The bag and what is worn, as one record. Where an item is worn is kept by its slots; what
    /// it brought is not kept, it is brought again when the record is restored.
    pub fn save_bag(&self, inventory: &Inventory) -> Result<Vec<u8>, InventoryError> {
        let mut writer = Writer::new(KIND, VERSION);
        writer.bytes(&inventory.to_bytes()?).map_err(refused)?;
        writer.u8(u8::try_from(self.worn.len()).map_err(|_| InventoryError::BadRecord)?);
        for worn in &self.worn {
            let len = inventory
                .catalog()
                .get(worn.item.proto)
                .ok_or(InventoryError::NoSuchPrototype)?
                .state
                .len;
            writer.u64(worn.slots.bits());
            writer.u32(worn.item.proto.0);
            writer.u8(len);
            for value in worn.item.state.iter().take(usize::from(len)) {
                writer.i64(*value);
            }
        }
        writer.finish().map_err(refused)
    }

    /// Puts a saved bag and what was worn in its place. What is worn now and is worn again
    /// keeps what it brought; the rest is taken away and what is new is brought. When it cannot
    /// be done, nothing has changed.
    pub fn restore_bag(
        &mut self,
        world: &mut World,
        inventory: &mut Inventory,
        kits: &Kits,
        bytes: &[u8],
    ) -> Result<(), EquipError> {
        world.room(self.owner).ok_or(EquipError::NoOwner)?;
        let (bag, entries) = self.decode(inventory, bytes)?;
        // What is worn again is found among what is worn now, once each. What lost part of what
        // it brought is not the same any more: it is brought again.
        let mut matched: Vec<Option<usize>> = Vec::with_capacity(entries.len());
        for (slots, item) in &entries {
            let found = self.worn.iter().enumerate().position(|(at, worn)| {
                worn.slots == *slots
                    && worn.item.proto == item.proto
                    && worn.item.state == item.state
                    && !matched.contains(&Some(at))
                    && worn.receipt.standing(world)
            });
            matched.push(found);
        }
        // What is new brings its contribution while everything that stands is still there.
        let mut made: Vec<Result<usize, Grants>> = Vec::with_capacity(entries.len());
        for ((_, item), kept) in entries.iter().zip(&matched) {
            if let Some(at) = kept {
                made.push(Ok(*at));
                continue;
            }
            match self.prepare(world, kits, item) {
                Ok(receipt) => made.push(Err(receipt)),
                Err(error) => return Err(self.give_up(world, made, error)),
            }
        }
        if let Err(error) = self.confirm(world, kits, &entries, &made) {
            return Err(self.give_up(world, made, error));
        }
        // Everything stands: what is worn again keeps its receipt, the rest of the old goes.
        let mut old: Vec<Option<Worn>> = std::mem::take(&mut self.worn)
            .into_iter()
            .map(Some)
            .collect();
        let mut fresh = Vec::with_capacity(entries.len());
        for ((slots, item), plan) in entries.iter().zip(made) {
            match plan {
                Ok(at) => fresh.extend(old.get_mut(at).and_then(Option::take)),
                Err(receipt) => fresh.push(Worn {
                    slots: *slots,
                    item: *item,
                    receipt,
                }),
            }
        }
        let mut stuck = false;
        for worn in old.into_iter().flatten() {
            if let Err(left) = worn.receipt.undo(world) {
                self.orphans.push(left.into_remaining());
                stuck = true;
            }
        }
        self.worn = fresh;
        *inventory = bag;
        if stuck {
            return Err(EquipError::RollbackFailed);
        }
        Ok(())
    }

    /// Takes away what a load that cannot be done had brought, and says why it was refused.
    fn give_up(
        &mut self,
        world: &mut World,
        made: Vec<Result<usize, Grants>>,
        error: EquipError,
    ) -> EquipError {
        let mut stuck = false;
        for receipt in made.into_iter().rev().filter_map(Result::err) {
            if let Err(left) = receipt.undo(world) {
                self.orphans.push(left.into_remaining());
                stuck = true;
            }
        }
        match (stuck, error) {
            (true, _) | (_, EquipError::RollbackFailed) => EquipError::RollbackFailed,
            (_, EquipError::NoOwner) => EquipError::NoOwner,
            _ => EquipError::RestoreConflict,
        }
    }

    /// Before anything is taken off: the owner is still there, and no item of the record would
    /// lose what it asks for with what the load takes off. Each item is looked at as it was put
    /// on, after the ones before it in the record.
    fn confirm(
        &self,
        world: &World,
        kits: &Kits,
        entries: &[(SlotSet, Item)],
        made: &[Result<usize, Grants>],
    ) -> Result<(), EquipError> {
        let counts = world.tags(self.owner).ok_or(EquipError::NoOwner)?;
        let table = world.table();
        let outgoing: Vec<TagId> = self
            .worn
            .iter()
            .enumerate()
            .filter(|(at, _)| {
                !made
                    .iter()
                    .any(|plan| matches!(plan, Ok(kept) if kept == at))
            })
            .flat_map(|(_, worn)| worn.receipt.held_tags(world))
            .collect();
        let mut later: Vec<TagId> = Vec::new();
        for ((_, item), plan) in entries.iter().zip(made).rev() {
            let receipt = match plan {
                Ok(at) => {
                    &self
                        .worn
                        .get(*at)
                        .ok_or(EquipError::RestoreConflict)?
                        .receipt
                }
                Err(receipt) => receipt,
            };
            later.extend(receipt.held_tags(world));
            let Some(kit) = kits.get(item.proto) else {
                continue;
            };
            let holds = |taken_off: &[TagId]| {
                kit.requirement.holds_with(|wanted| {
                    let gone = later
                        .iter()
                        .chain(taken_off)
                        .filter(|held| table.is_a(**held, wanted))
                        .count();
                    usize::try_from(counts.count(wanted)).is_ok_and(|held| held > gone)
                })
            };
            if holds(&[]) && !holds(&outgoing) {
                return Err(EquipError::RestoreConflict);
            }
        }
        Ok(())
    }

    /// Takes away everything this equipment brought, for an owner that outlives its bag. What was
    /// worn is not put anywhere: it goes with the bag.
    pub fn detach(&mut self, world: &mut World) -> Result<(), EquipError> {
        let mut stuck = false;
        for worn in std::mem::take(&mut self.worn) {
            if let Err(left) = worn.receipt.undo(world) {
                self.orphans.push(left.into_remaining());
                stuck = true;
            }
        }
        for receipt in std::mem::take(&mut self.orphans) {
            if let Err(left) = receipt.undo(world) {
                self.orphans.push(left.into_remaining());
                stuck = true;
            }
        }
        if stuck {
            return Err(EquipError::RollbackFailed);
        }
        Ok(())
    }

    /// What the record says, whole and valid, before anything is touched.
    fn decode(
        &self,
        inventory: &Inventory,
        bytes: &[u8],
    ) -> Result<(Inventory, Vec<(SlotSet, Item)>), EquipError> {
        let bad = |_| EquipError::Inventory(InventoryError::BadRecord);
        let mut reader = Reader::open(bytes, KIND, VERSION, limit(inventory)).map_err(bad)?;
        if reader.version() != VERSION {
            return Err(bad(SnapshotError::Version));
        }
        let inner = reader
            .bytes(Inventory::snapshot_limit(inventory.rules()))
            .map_err(bad)?;
        let count = reader.u8().map_err(bad)?;
        if count > SlotId::COUNT {
            return Err(bad(SnapshotError::Invalid));
        }
        let catalog = inventory.catalog();
        let mut entries = Vec::with_capacity(usize::from(count));
        let mut taken = SlotSet::default();
        for _ in 0..count {
            let slots = SlotSet::from_bits(reader.u64().map_err(bad)?);
            let proto = ItemProtoId(reader.u32().map_err(bad)?);
            let len = reader.u8().map_err(bad)?;
            let held = catalog
                .get(proto)
                .ok_or(EquipError::Inventory(InventoryError::NoSuchPrototype))?;
            let (allowed, fills) = (held.slots, u32::from(held.fills));
            if len != held.state.len
                || allowed.is_empty()
                || slots.bits() & !allowed.bits() != 0
                || slots.bits().count_ones() != fills
                || taken.overlaps(slots)
            {
                return Err(bad(SnapshotError::Invalid));
            }
            let mut state = held.state.defaults();
            for value in state.iter_mut().take(usize::from(len)) {
                *value = reader.i64().map_err(bad)?;
            }
            taken = taken.union(slots);
            entries.push((
                slots,
                Item {
                    proto,
                    count: 1,
                    state,
                    at: None,
                },
            ));
        }
        reader.end().map_err(bad)?;
        let bag = Inventory::from_bytes(catalog.clone(), *inventory.rules(), inner)?;
        Ok((bag, entries))
    }
}
