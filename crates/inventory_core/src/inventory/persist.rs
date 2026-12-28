//! The byte snapshot of an inventory: what a game's save record carries. Items are named, and a
//! record is checked name by name against the content of today.

use super::grid::{Cells, Placement};
use super::{Inventory, Item, Rules};
use crate::catalog::{Catalog, MAX_STATE};
use crate::error::InventoryError;
use crate::ids::ItemProtoId;
use crate::record::LoadError;
use snapshot::{MAX_NAME, Reader, Resolved, SnapshotError, Writer};
use std::rc::Rc;

const KIND: u32 = u32::from_le_bytes(*b"INV1");
pub(crate) const VERSION: u16 = 4;
/// Items by name, from before a record named its bag.
const UNDEFINED: u16 = 3;
/// Items by row number, under the signature of the content.
pub(crate) const SIGNED: u16 = 2;
const BYTES_PER_ITEM: usize = 2 + 4 + MAX_NAME + 4 + 1 + 8 * MAX_STATE + 4;
/// A record is read in full to say why it is refused, even when the bag now holds fewer.
const ROOM_TO_REFUSE: usize = 1024;

/// An item of a record, matched to the content of today.
struct Stored {
    index: u16,
    proto: ItemProtoId,
    count: u32,
    state: [i64; MAX_STATE],
    at: Option<Placement>,
}

fn read_place(reader: &mut Reader<'_>) -> Result<Option<Placement>, SnapshotError> {
    Ok(if reader.bool()? {
        Some(Placement {
            x: reader.u8()?,
            y: reader.u8()?,
            turned: reader.bool()?,
        })
    } else {
        None
    })
}

impl Inventory {
    /// The most bytes a snapshot of an inventory with these rules can take.
    #[must_use]
    pub fn snapshot_limit(rules: &Rules) -> usize {
        Self::limit_of(rules.max_items)
    }

    fn limit_of(most: u16) -> usize {
        72 + MAX_NAME + usize::from(most).max(ROOM_TO_REFUSE) * BYTES_PER_ITEM
    }

    /// The most bytes of a record this inventory reads, of any definition it can have.
    pub(crate) fn record_limit(&self) -> usize {
        Self::limit_of(self.most_items())
    }

    /// The whole content, with its revision and the definition it was changed to.
    pub fn to_bytes(&self) -> Result<Vec<u8>, InventoryError> {
        let refused = |_: SnapshotError| InventoryError::BadRecord;
        let mut writer = Writer::new(KIND, VERSION);
        if self.catalog.items.is_empty() && !self.is_empty() {
            return Err(InventoryError::Unnamed);
        }
        writer.u64(self.revision);
        let definition = match self.changed_definition() {
            Some(id) => self.catalog.bag_name(id).ok_or(InventoryError::Unnamed)?,
            None => "",
        };
        writer.name(definition).map_err(refused)?;
        writer.u16(u16::try_from(self.len()).map_err(|_| InventoryError::BadRecord)?);
        for (id, item) in self.iter() {
            let len = self.shape(item.proto)?.state_len;
            let name = self
                .catalog
                .item_name(item.proto)
                .ok_or(InventoryError::Unnamed)?;
            writer.u16(id.index);
            writer.name(name).map_err(refused)?;
            writer.u32(item.count);
            writer.u8(u8::try_from(len).map_err(|_| InventoryError::BadRecord)?);
            for value in item.state.iter().take(len) {
                writer.i64(*value);
            }
            writer.bool(item.at.is_some());
            if let Some(at) = item.at {
                writer.u8(at.x);
                writer.u8(at.y);
                writer.bool(at.turned);
            }
        }
        writer.finish().map_err(refused)
    }

    /// An inventory of this catalog and these rules from a snapshot, or the reason it cannot be
    /// one. A record that names a bag definition takes that one instead of the rules. Items the
    /// content moved or removed are followed; nothing of a refused record is kept.
    pub fn from_bytes(catalog: Rc<Catalog>, rules: Rules, bytes: &[u8]) -> Result<Self, LoadError> {
        Self::new(catalog, rules)
            .ok_or(SnapshotError::Invalid)?
            .load(bytes)
    }

    /// A record read as this inventory was made: its definition, unless the record says it
    /// was changed to another. This one is left as it is.
    pub(crate) fn load(&self, bytes: &[u8]) -> Result<Self, LoadError> {
        let mut found = self.blank().ok_or(SnapshotError::Invalid)?;
        let mut reader = Reader::open(bytes, KIND, VERSION, self.record_limit())?;
        let stored = match reader.version() {
            version @ (VERSION | UNDEFINED) => {
                let revision = reader.u64()?;
                let lost = if version == VERSION {
                    found.read_definition(&mut reader)?
                } else {
                    None
                };
                found.revision = revision;
                match (found.read_named(&mut reader), lost) {
                    (Ok(stored), None) => stored,
                    (Ok(_), Some(bag)) => return Err(LoadError::Unknown(vec![bag])),
                    (Err(LoadError::Unknown(mut names)), Some(bag)) => {
                        names.insert(0, bag);
                        return Err(LoadError::Unknown(names));
                    }
                    (Err(error), _) => return Err(error),
                }
            }
            SIGNED => {
                let schema = reader.u64()?;
                if schema == 0 || schema != found.catalog.schema() {
                    return Err(LoadError::Signature);
                }
                found.revision = reader.u64()?;
                found.read_numbered(&mut reader)?
            }
            _ => return Err(SnapshotError::Version.into()),
        };
        reader.end()?;
        found.place_stored(stored)?;
        Ok(found)
    }

    /// Takes the definition a record names. Gives the name back when the content has lost it
    /// with no moved row; a removed one leaves the bag as it was made.
    fn read_definition(&mut self, reader: &mut Reader<'_>) -> Result<Option<String>, LoadError> {
        let Some(name) = reader.optional_name()? else {
            return Ok(None);
        };
        match self.catalog.bags.resolve(name) {
            Resolved::Found(id) => *self = self.blank_of(id).ok_or(SnapshotError::Invalid)?,
            Resolved::Removed => {}
            Resolved::Unknown => return Ok(Some(["bag ", name].concat())),
        }
        Ok(None)
    }

    fn read_named(&self, reader: &mut Reader<'_>) -> Result<Vec<Stored>, LoadError> {
        let mut stored = Vec::new();
        let mut unknown: Vec<String> = Vec::new();
        let saved = reader.u16()?;
        // With nothing to match, content that names nothing takes the record all the same.
        if saved > 0 && self.catalog.items.is_empty() {
            return Err(LoadError::Unnamed);
        }
        for _ in 0..saved {
            let index = reader.u16()?;
            let name = reader.name()?;
            let count = reader.u32()?;
            let len = usize::from(reader.u8()?);
            if len > MAX_STATE {
                return Err(SnapshotError::Invalid.into());
            }
            let mut saved = [0; MAX_STATE];
            for value in saved.iter_mut().take(len) {
                *value = reader.i64()?;
            }
            let at = read_place(reader)?;
            let proto = match self.catalog.items.resolve(name) {
                Resolved::Found(proto) => proto,
                Resolved::Removed => continue,
                Resolved::Unknown => {
                    let listed = ["item ", name].concat();
                    if !unknown.contains(&listed) {
                        unknown.push(listed);
                    }
                    continue;
                }
            };
            let held = &self.catalog.get(proto).ok_or(SnapshotError::Invalid)?.state;
            if len > held.len() {
                return Err(LoadError::State(name.to_owned()));
            }
            // Numbers the item gained since the save keep their starting value.
            let mut state = held.defaults();
            for (value, kept) in state.iter_mut().zip(saved).take(len) {
                *value = kept;
            }
            stored.push(Stored {
                index,
                proto,
                count,
                state,
                at,
            });
        }
        if unknown.is_empty() {
            Ok(stored)
        } else {
            Err(LoadError::Unknown(unknown))
        }
    }

    fn read_numbered(&self, reader: &mut Reader<'_>) -> Result<Vec<Stored>, LoadError> {
        let mut stored = Vec::new();
        for _ in 0..reader.u16()? {
            let index = reader.u16()?;
            let proto = ItemProtoId(reader.u32()?);
            let count = reader.u32()?;
            let held = &self.catalog.get(proto).ok_or(SnapshotError::Invalid)?.state;
            let mut state = held.defaults();
            for value in state.iter_mut().take(held.len()) {
                *value = reader.i64()?;
            }
            let at = read_place(reader)?;
            stored.push(Stored {
                index,
                proto,
                count,
                state,
                at,
            });
        }
        Ok(stored)
    }

    fn name_of(&self, proto: ItemProtoId) -> String {
        self.catalog
            .item_name(proto)
            .map_or_else(|| proto.0.to_string(), str::to_owned)
    }

    /// Puts the items of a record in an empty inventory, within the limits of today. An item
    /// keeps its number and its place while both are still free.
    fn place_stored(&mut self, stored: Vec<Stored>) -> Result<(), LoadError> {
        if stored.len() > usize::from(self.rules.max_items) {
            return Err(LoadError::TooMany);
        }
        let mut cells = Cells::new(self.rules.grid);
        let mut mass = 0_u64;
        let mut numbers: Vec<u16> = Vec::with_capacity(stored.len());
        let mut places = Vec::with_capacity(stored.len());
        for item in &stored {
            let shape = self.shape(item.proto).map_err(|_| SnapshotError::Invalid)?;
            if item.count == 0 || numbers.contains(&item.index) {
                return Err(SnapshotError::Invalid.into());
            }
            numbers.push(item.index);
            if item.count > shape.max_stack {
                return Err(LoadError::Stack {
                    item: self.name_of(item.proto),
                    count: item.count,
                    most: shape.max_stack,
                });
            }
            mass += u64::from(shape.mass.0) * u64::from(item.count);
            let kept = match (self.rules.grid, item.at) {
                (Some(grid), Some(at)) => cells.is_free(grid, at, shape.size, None).then_some(at),
                _ => None,
            };
            if let Some(at) = kept {
                cells.mark(at, shape.size, true);
            }
            places.push(kept);
        }
        if self
            .rules
            .capacity
            .is_some_and(|capacity| mass > u64::from(capacity.0))
        {
            return Err(LoadError::TooHeavy);
        }
        if let Some(grid) = self.rules.grid {
            for (item, place) in stored.iter().zip(&mut places) {
                if place.is_some() {
                    continue;
                }
                let shape = self.shape(item.proto).map_err(|_| SnapshotError::Invalid)?;
                let Some(at) = cells.find(grid, shape.size) else {
                    return Err(LoadError::NoRoom(self.name_of(item.proto)));
                };
                cells.mark(at, shape.size, true);
                *place = Some(at);
            }
        }
        // Numbers past what the bag now holds are given again, after those that stay.
        let limit = self.rules.max_items;
        let mut free = std::mem::take(&mut self.free);
        free.retain(|number| !numbers.contains(number));
        for (item, at) in stored.into_iter().zip(places) {
            let index = if item.index < limit {
                item.index
            } else {
                free.pop().ok_or(LoadError::TooMany)?
            };
            let slot = self
                .slots
                .get_mut(usize::from(index))
                .ok_or(SnapshotError::Invalid)?;
            slot.item = Some(Item {
                proto: item.proto,
                count: item.count,
                state: item.state,
                at,
            });
        }
        self.free = free;
        self.cells = cells;
        self.mass = mass;
        Ok(())
    }
}
