//! Item prototypes, fixed when the table is built.

use crate::ids::{ItemProtoId, Mass, SlotSet};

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
}

impl Catalog {
    /// The signature of the content this catalog was built for; zero when it has none.
    #[must_use]
    pub const fn schema(&self) -> u64 {
        self.schema
    }

    /// The same catalog bound to the signature of its content, which saves are checked against.
    #[must_use]
    pub const fn with_schema(mut self, schema: u64) -> Self {
        self.schema = schema;
        self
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
