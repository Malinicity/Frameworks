//! Item prototypes, fixed when the table is built.

use crate::ids::{BagId, ItemProtoId, Mass, SlotId, SlotSet};
use crate::inventory::Rules;
use snapshot::{NameError, Names};
use std::collections::BTreeMap;

/// State slots one item may carry (durability, charges, ...).
pub const MAX_STATE: usize = 8;

/// The typed per-item state of a prototype: how many slots, and their start values.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StateSchema {
    pub(crate) len: u8,
    pub(crate) defaults: [i64; MAX_STATE],
}

impl StateSchema {
    /// `None` when there are more than `MAX_STATE` defaults.
    #[must_use]
    pub fn new(defaults: &[i64]) -> Option<Self> {
        let mut held = [0; MAX_STATE];
        held.get_mut(..defaults.len())?.copy_from_slice(defaults);
        Some(Self {
            len: u8::try_from(defaults.len()).ok()?,
            defaults: held,
        })
    }

    #[must_use]
    pub fn none() -> Self {
        Self {
            len: 0,
            defaults: [0; MAX_STATE],
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn defaults(&self) -> [i64; MAX_STATE] {
        self.defaults
    }
}

/// What every item of a kind has in common.
#[derive(Clone, Debug)]
pub struct ItemPrototype {
    /// Width and height in grid cells.
    pub size: (u8, u8),
    pub mass: Mass,
    /// Most units in one stack; one for an item that does not stack.
    pub max_stack: u32,
    /// The slots it may be equipped to; empty when it cannot be equipped.
    pub slots: SlotSet,
    /// How many of those it fills at once: two for a two-handed weapon whose
    /// slots are both hands, one for a ring that fits either hand.
    pub fills: u8,
    pub state: StateSchema,
}

/// Why a catalog could not be built.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogError {
    /// A size of zero, or a stack of zero.
    Empty,
    /// More prototypes than an id can number.
    TooMany,
}

/// The prototypes of a game, numbered by order of adding.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    protos: Vec<ItemPrototype>,
    schema: u64,
    pub(crate) items: Names<ItemProtoId>,
    pub(crate) slots: Names<SlotId>,
    icons: BTreeMap<ItemProtoId, Box<str>>,
    pub(crate) bags: Names<BagId>,
    bag_rules: Vec<Rules>,
}

impl Catalog {
    /// The signature of the content this catalog was built for; zero when it has none. Only a
    /// record of the earlier form, which names nothing, is checked against it.
    #[must_use]
    pub const fn schema(&self) -> u64 {
        self.schema
    }

    /// The same catalog bound to the signature of its content.
    #[must_use]
    pub const fn with_schema(mut self, schema: u64) -> Self {
        self.schema = schema;
        self
    }

    /// The same catalog with the names saved records call its items by.
    pub fn with_item_names(mut self, names: &[(&str, ItemProtoId)]) -> Result<Self, NameError> {
        self.items.set(names)?;
        Ok(self)
    }

    /// The same catalog with the names saved records call the equipment slots by.
    pub fn with_slot_names(mut self, names: &[(&str, SlotId)]) -> Result<Self, NameError> {
        self.slots.set(names)?;
        Ok(self)
    }

    /// Items renamed or removed since records were written: old name and new name, where an
    /// empty new name drops the item from a record.
    #[must_use]
    pub fn with_moved_items(mut self, rows: &[(&str, &str)]) -> Self {
        self.items.set_moved(rows);
        self
    }

    /// Slots renamed since records were written: old name and new name.
    #[must_use]
    pub fn with_moved_slots(mut self, rows: &[(&str, &str)]) -> Self {
        self.slots.set_moved(rows);
        self
    }

    /// The same catalog with the pictures a screen shows its items with: the path of each,
    /// as the game names its files. An empty path gives an item none.
    #[must_use]
    pub fn with_item_icons(mut self, rows: &[(ItemProtoId, &str)]) -> Self {
        let given = rows.iter().filter(|(_, path)| !path.is_empty());
        self.icons = given.map(|(id, path)| (*id, (*path).into())).collect();
        self
    }

    #[must_use]
    pub fn item_icon(&self, id: ItemProtoId) -> Option<&str> {
        self.icons.get(&id).map(|path| &**path)
    }

    #[must_use]
    pub fn item_name(&self, id: ItemProtoId) -> Option<&str> {
        self.items.name(id)
    }

    /// The same catalog with the bags the content defines, numbered in this order. An
    /// inventory can be made with one and changed to another.
    pub fn with_bags(mut self, bags: &[(&str, Rules)]) -> Result<Self, NameError> {
        let names: Vec<(&str, BagId)> = bags
            .iter()
            .zip(0..=u16::MAX)
            .map(|((name, _), at)| (*name, BagId(at)))
            .collect();
        if names.len() != bags.len() {
            return Err(NameError::Repeated);
        }
        self.bags.set(&names)?;
        self.bag_rules = bags.iter().map(|(_, rules)| *rules).collect();
        Ok(self)
    }

    /// Bags renamed or removed since records were written: old name and new name, where an
    /// empty new name leaves a record with the bag it is read into.
    #[must_use]
    pub fn with_moved_bags(mut self, rows: &[(&str, &str)]) -> Self {
        self.bags.set_moved(rows);
        self
    }

    /// The rules of a bag definition.
    #[must_use]
    pub fn bag(&self, id: BagId) -> Option<Rules> {
        self.bag_rules.get(usize::from(id.0)).copied()
    }

    /// The definition of this name.
    #[must_use]
    pub fn find_bag(&self, name: &str) -> Option<BagId> {
        self.bags.find(name)
    }

    /// The definition an inventory has when nothing says which: the first.
    #[must_use]
    pub fn first_bag(&self) -> Option<BagId> {
        self.bag_rules.first().map(|_| BagId(0))
    }

    #[must_use]
    pub fn bag_name(&self, id: BagId) -> Option<&str> {
        self.bags.name(id)
    }

    /// The most items any definition holds.
    pub(crate) fn most_items(&self) -> u16 {
        let limits = self.bag_rules.iter().map(|rules| rules.max_items);
        limits.fold(0, u16::max)
    }

    #[must_use]
    pub fn get(&self, id: ItemProtoId) -> Option<&ItemPrototype> {
        self.protos.get(usize::try_from(id.0).ok()?)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.protos.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.protos.is_empty()
    }
}

/// Collects prototypes, checking each as it comes.
#[derive(Debug, Default)]
pub struct CatalogBuilder {
    catalog: Catalog,
}

impl CatalogBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, proto: ItemPrototype) -> Result<ItemProtoId, CatalogError> {
        if proto.size.0 == 0 || proto.size.1 == 0 || proto.max_stack == 0 {
            return Err(CatalogError::Empty);
        }
        let id = u32::try_from(self.catalog.protos.len()).map_err(|_| CatalogError::TooMany)?;
        self.catalog.protos.push(proto);
        Ok(ItemProtoId(id))
    }

    #[must_use]
    pub fn build(self) -> Catalog {
        self.catalog
    }
}
