//! Why an operation was refused.

/// A refusal. The inventory is as it was before the call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryError {
    /// The id is stale or was never an item of this inventory.
    NoSuchItem,
    /// The prototype is not in the catalog.
    NoSuchPrototype,
    /// A count of zero, or more than a stack holds.
    BadCount,
    /// The state differs, or the prototypes do, so the stacks cannot merge.
    Incompatible,
    /// The grid has no room for the item there.
    NoRoom,
    /// The position is outside the grid, or the item may not turn.
    BadPlace,
    /// The weight would pass the capacity.
    TooHeavy,
    /// The inventory holds as many items as it may.
    Full,
    /// The inventory has no grid.
    NoGrid,
    /// The inventory holds fewer of it than asked.
    NotEnough,
    /// The inventory cannot be written as a record.
    BadRecord,
    /// The content has no name for an item, a slot or a bag that a record would hold.
    Unnamed,
    /// The catalog has no such bag definition, or its rules hold nothing.
    NoSuchDefinition,
}
