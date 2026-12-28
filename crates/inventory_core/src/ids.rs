//! Typed identities and measures.

/// A bag definition in the catalog: the row number of the bag table.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct BagId(pub u16);

/// A prototype in the catalog: the row number of the item table.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ItemProtoId(pub u32);

/// An equipment slot.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SlotId(u8);

impl SlotId {
    /// Most slots a game can declare.
    pub const COUNT: u8 = 64;

    /// `None` when the slot is past `COUNT`.
    #[must_use]
    pub fn new(number: u8) -> Option<Self> {
        (number < Self::COUNT).then_some(Self(number))
    }

    #[must_use]
    pub fn number(self) -> u8 {
        self.0
    }
}

/// A set of slots, for an item that fills more than one (a two-handed weapon).
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct SlotSet(u64);

impl SlotSet {
    #[must_use]
    pub fn of(slots: &[SlotId]) -> Self {
        Self(slots.iter().fold(0, |bits, slot| bits | 1 << slot.0))
    }

    #[must_use]
    pub fn bits(self) -> u64 {
        self.0
    }

    #[must_use]
    pub fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub fn contains(self, slot: SlotId) -> bool {
        self.0 >> slot.0 & 1 == 1
    }

    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Weight in thousandths: sums are exact, so a bag that fits an item always
/// says so, however the items came and went.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Mass(pub u32);

/// An item held by an inventory. A removed item's id is refused afterwards,
/// even when its place has been taken again.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ItemId {
    pub(crate) index: u16,
    pub(crate) generation: u16,
}

impl ItemId {
    /// The position in the arena, for a game that keeps per-item data beside it.
    #[must_use]
    pub fn index(self) -> usize {
        usize::from(self.index)
    }
}
