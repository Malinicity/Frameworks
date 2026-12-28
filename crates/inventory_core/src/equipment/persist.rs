//! The bag and what is worn, saved and restored together: a worn item is not in the bag, so a
//! record of the bag alone would lose it. Items and slots are named.

use super::grants::Grants;
use super::kit::Kits;
use super::wear::{EquipError, Equipment, Worn};
use crate::catalog::{Catalog, MAX_STATE};
use crate::error::InventoryError;
use crate::ids::{ItemProtoId, SlotId, SlotSet};
use crate::inventory::{Inventory, Item, SIGNED};
use crate::record::LoadError;
use gas_core::tags::TagId;
use gas_core::world::World;
use snapshot::{MAX_NAME, Reader, Resolved, SnapshotError, Writer};
use std::fmt;

const KIND: u32 = u32::from_le_bytes(*b"BAG2");
const VERSION: u16 = 3;
/// Items and slots by number, inside the signed form of the inventory.
const NUMBERED: u16 = 2;

/// Why a saved bag was not put back. Nothing has changed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BagError {
    /// The record cannot be read as a bag of this content.
    Record(LoadError),
    /// The world did not let what was worn be worn again.
    Equip(EquipError),
}

impl From<LoadError> for BagError {
    fn from(error: LoadError) -> Self {
        Self::Record(error)
    }
}

impl From<SnapshotError> for BagError {
    fn from(error: SnapshotError) -> Self {
        Self::Record(error.into())
    }
}

impl From<EquipError> for BagError {
    fn from(error: EquipError) -> Self {
        Self::Equip(error)
    }
}

impl fmt::Display for BagError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(error) => error.fmt(out),
            Self::Equip(error) => {
                out.write_str("what was worn cannot be worn again (")?;
                fmt::Debug::fmt(error, out)?;
                out.write_str(")")
            }
        }
    }
}

fn limit(inventory: &Inventory) -> usize {
    let slots = usize::from(SlotId::COUNT);
    64 + inventory.record_limit()
        + slots * (1 + 4 + MAX_NAME + 1 + 8 * MAX_STATE + slots * (4 + MAX_NAME))
}

/// The slots of a worn entry and the item in them.
type Entry = (SlotSet, Item);

/// One worn item of a current record, matched to today's content. `None` when it was removed.
fn read_named(
    reader: &mut Reader<'_>,
    catalog: &Catalog,
    unknown: &mut Vec<String>,
) -> Result<Option<Entry>, LoadError> {
    let mut slots = SlotSet::default();
    let mut lost = Vec::new();
    let mut removed = false;
    let named = reader.u8()?;
    if named > SlotId::COUNT {
        return Err(SnapshotError::Invalid.into());
    }
    for _ in 0..named {
        let slot = reader.name()?;
        match catalog.slots.resolve(slot) {
            Resolved::Found(slot) => slots = slots.union(SlotSet::of(&[slot])),
            Resolved::Removed => removed = true,
            Resolved::Unknown => lost.push(["slot ", slot].concat()),
        }
    }
    let name = reader.name()?;
    let len = usize::from(reader.u8()?);
    if len > MAX_STATE {
        return Err(SnapshotError::Invalid.into());
    }
    let mut saved = [0; MAX_STATE];
    for value in saved.iter_mut().take(len) {
        *value = reader.i64()?;
    }
    let mut note = |listed: String| {
        if !unknown.contains(&listed) {
            unknown.push(listed);
        }
    };
    let proto = match catalog.items.resolve(name) {
        Resolved::Found(proto) => proto,
        // What was removed is gone, wherever it was worn.
        Resolved::Removed => return Ok(None),
        Resolved::Unknown => {
            note(["item ", name].concat());
            lost.into_iter().for_each(note);
            return Ok(None);
        }
    };
    if !lost.is_empty() {
        lost.into_iter().for_each(note);
        return Ok(None);
    }
    let held = catalog.get(proto).ok_or(SnapshotError::Invalid)?;
    if len > held.state.len() {
        return Err(LoadError::State(name.to_owned()));
    }
    let fits = !removed
        && !held.slots.is_empty()
        && slots.bits() & !held.slots.bits() == 0
        && slots.bits().count_ones() == u32::from(held.fills);
    if !fits {
        return Err(LoadError::Slots(name.to_owned()));
    }
    let mut state = held.state.defaults();
    for (value, kept) in state.iter_mut().zip(saved).take(len) {
        *value = kept;
    }
    Ok(Some((slots, worn_item(proto, state))))
}

/// One worn item of the signed form, whose content is this one.
fn read_numbered(reader: &mut Reader<'_>, catalog: &Catalog) -> Result<Entry, LoadError> {
    let slots = SlotSet::from_bits(reader.u64()?);
    let proto = ItemProtoId(reader.u32()?);
    let len = reader.u8()?;
    let held = catalog.get(proto).ok_or(SnapshotError::Invalid)?;
    let (allowed, fills) = (held.slots, u32::from(held.fills));
    if len != held.state.len
        || allowed.is_empty()
        || slots.bits() & !allowed.bits() != 0
        || slots.bits().count_ones() != fills
    {
        return Err(SnapshotError::Invalid.into());
    }
    let mut state = held.state.defaults();
    for value in state.iter_mut().take(usize::from(len)) {
        *value = reader.i64()?;
    }
    Ok((slots, worn_item(proto, state)))
}

fn worn_item(proto: ItemProtoId, state: [i64; MAX_STATE]) -> Item {
    Item {
        proto,
        count: 1,
        state,
        at: None,
    }
}

impl Equipment {
    /// The bag and what is worn, as one record. Where an item is worn is kept by the names of
    /// its slots; what it brought is not kept, it is brought again when the record is restored.
    pub fn save_bag(&self, inventory: &Inventory) -> Result<Vec<u8>, InventoryError> {
        let refused = |_: SnapshotError| InventoryError::BadRecord;
        let mut writer = Writer::new(KIND, VERSION);
        writer.bytes(&inventory.to_bytes()?).map_err(refused)?;
        writer.u8(u8::try_from(self.worn.len()).map_err(|_| InventoryError::BadRecord)?);
        let catalog = inventory.catalog();
        for worn in &self.worn {
            let len = catalog
                .get(worn.item.proto)
                .ok_or(InventoryError::NoSuchPrototype)?
                .state
                .len;
            let slots = (0..SlotId::COUNT)
                .filter_map(SlotId::new)
                .filter(|slot| worn.slots.contains(*slot));
            writer.u8(u8::try_from(worn.slots.bits().count_ones())
                .map_err(|_| InventoryError::BadRecord)?);
            for slot in slots {
                let name = catalog.slots.name(slot).ok_or(InventoryError::Unnamed)?;
                writer.name(name).map_err(refused)?;
            }
            let name = catalog
                .item_name(worn.item.proto)
                .ok_or(InventoryError::Unnamed)?;
            writer.name(name).map_err(refused)?;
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
    ) -> Result<(), BagError> {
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
                Err(error) => return Err(self.give_up(world, made, error).into()),
            }
        }
        if let Err(error) = self.confirm(world, kits, &entries, &made) {
            return Err(self.give_up(world, made, error).into());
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
            return Err(EquipError::RollbackFailed.into());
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

    /// What the record says, whole and valid, before anything is touched. Every name the
    /// content lost, in the bag or worn, is listed at once.
    fn decode(
        &self,
        inventory: &Inventory,
        bytes: &[u8],
    ) -> Result<(Inventory, Vec<Entry>), LoadError> {
        let mut reader = Reader::open(bytes, KIND, VERSION, limit(inventory))?;
        let version = reader.version();
        if version != VERSION && version != NUMBERED {
            return Err(SnapshotError::Version.into());
        }
        let inner = reader.bytes(inventory.record_limit())?;
        // The signed form signs the inventory inside it, and only that one may hold numbers.
        let header = Reader::open(
            inner,
            u32::from_le_bytes(*b"INV1"),
            crate::inventory::VERSION,
            inner.len(),
        )?;
        if (version == NUMBERED) != (header.version() == SIGNED) {
            return Err(SnapshotError::Version.into());
        }
        let count = reader.u8()?;
        if count > SlotId::COUNT {
            return Err(SnapshotError::Invalid.into());
        }
        let catalog = inventory.catalog();
        let read = || inventory.load(inner);
        // A signed record is not read by number before its signature was found to be ours.
        let signed = if version == NUMBERED {
            Some(read()?)
        } else {
            None
        };
        let mut entries = Vec::with_capacity(usize::from(count));
        let mut unknown = Vec::new();
        let mut taken = SlotSet::default();
        for _ in 0..count {
            let entry = if version == NUMBERED {
                Some(read_numbered(&mut reader, catalog)?)
            } else {
                read_named(&mut reader, catalog, &mut unknown)?
            };
            if let Some((slots, item)) = entry {
                if taken.overlaps(slots) {
                    return Err(SnapshotError::Invalid.into());
                }
                taken = taken.union(slots);
                entries.push((slots, item));
            }
        }
        reader.end()?;
        if let Some(bag) = signed {
            return Ok((bag, entries));
        }
        match read() {
            Ok(bag) if unknown.is_empty() => Ok((bag, entries)),
            Ok(_) => Err(LoadError::Unknown(unknown)),
            Err(LoadError::Unknown(mut listed)) => {
                listed.extend(
                    unknown
                        .into_iter()
                        .filter(|name| !listed.contains(name))
                        .collect::<Vec<_>>(),
                );
                Err(LoadError::Unknown(listed))
            }
            Err(error) => Err(error),
        }
    }
}
