//! One bag's exchange of several items at once: a bridge for graphs over
//! `inventory_core`, which keeps the whole bundle or none of it.

use super::ItemBag;
use crate::content::{Content, current};
use godot::prelude::*;
use inventory_core::{Inventory, InventoryError, Need, Offer};

/// What one side of a bundle may hold.
const MAX_BUNDLE_LINES: usize = 64;

/// The answer of a bundle, as the number a graph reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i64)]
pub(super) enum BundleStatus {
    Success = 0,
    NotReady = 1,
    MismatchedLengths = 2,
    EmptyBundle = 3,
    TooManyLines = 4,
    InvalidCount = 5,
    UnknownPrototype = 6,
    NoSuchItem = 7,
    Incompatible = 8,
    NoRoom = 9,
    BadPlace = 10,
    TooHeavy = 11,
    Full = 12,
    NoGrid = 13,
    NotEnough = 14,
    BadRecord = 15,
}

impl From<InventoryError> for BundleStatus {
    fn from(error: InventoryError) -> Self {
        match error {
            InventoryError::NoSuchItem => Self::NoSuchItem,
            InventoryError::NoSuchPrototype | InventoryError::NoSuchDefinition => {
                Self::UnknownPrototype
            }
            InventoryError::BadCount => Self::InvalidCount,
            InventoryError::Incompatible => Self::Incompatible,
            InventoryError::NoRoom => Self::NoRoom,
            InventoryError::BadPlace => Self::BadPlace,
            InventoryError::TooHeavy => Self::TooHeavy,
            InventoryError::Full => Self::Full,
            InventoryError::NoGrid => Self::NoGrid,
            InventoryError::NotEnough => Self::NotEnough,
            InventoryError::BadRecord | InventoryError::Unnamed => Self::BadRecord,
        }
    }
}

impl BundleStatus {
    fn of(result: Result<(), InventoryError>) -> Self {
        match result {
            Ok(()) => Self::Success,
            Err(error) => error.into(),
        }
    }

    pub(super) const fn code(self) -> i64 {
        self as i64
    }
}

fn positive_count(value: i64) -> Result<u32, BundleStatus> {
    match u32::try_from(value) {
        Ok(count) if count > 0 => Ok(count),
        _ => Err(BundleStatus::InvalidCount),
    }
}

/// The names and counts of one side, paired by position.
type Side<'a> = (&'a PackedStringArray, &'a PackedInt64Array);

/// What a bundle takes and what it gives, as the core asks for it.
struct Bundle {
    take: Vec<Need>,
    give: Vec<Offer>,
}

impl Bundle {
    fn build(
        bag: &Inventory,
        content: &Content,
        (take_names, take_counts): Side<'_>,
        (give_names, give_counts): Side<'_>,
    ) -> Result<Self, BundleStatus> {
        let (take_names, take_counts) = (take_names.as_slice(), take_counts.as_slice());
        let (give_names, give_counts) = (give_names.as_slice(), give_counts.as_slice());
        if take_names.len() != take_counts.len() || give_names.len() != give_counts.len() {
            return Err(BundleStatus::MismatchedLengths);
        }
        if take_names.is_empty() && give_names.is_empty() {
            return Err(BundleStatus::EmptyBundle);
        }
        if take_names.len() > MAX_BUNDLE_LINES || give_names.len() > MAX_BUNDLE_LINES {
            return Err(BundleStatus::TooManyLines);
        }
        let item = |name: &GString| {
            content
                .item(&name.to_string())
                .ok_or(BundleStatus::UnknownPrototype)
        };
        let mut take = Vec::with_capacity(take_names.len());
        for (name, &count) in take_names.iter().zip(take_counts) {
            let count = positive_count(count)?;
            take.push(Need {
                proto: item(name)?,
                count,
            });
        }
        let mut give = Vec::with_capacity(give_names.len());
        for (name, &count) in give_names.iter().zip(give_counts) {
            let count = positive_count(count)?;
            let offer = bag.offer(item(name)?, count);
            give.push(offer.ok_or(BundleStatus::UnknownPrototype)?);
        }
        Ok(Self { take, give })
    }
}

#[godot_api(secondary)]
impl ItemBag {
    /// Whether `exchange_bundle` would go through: 0, or why not. Changes nothing.
    #[func]
    pub fn can_exchange_bundle(
        &self,
        take_names: PackedStringArray,
        take_counts: PackedInt64Array,
        give_names: PackedStringArray,
        give_counts: PackedInt64Array,
    ) -> i64 {
        let (Some(content), Some(bag)) = (current(&self.content), self.inventory.as_ref()) else {
            return BundleStatus::NotReady.code();
        };
        let take = (&take_names, &take_counts);
        match Bundle::build(bag, &content, take, (&give_names, &give_counts)) {
            Ok(bundle) => BundleStatus::of(bag.can_exchange(&bundle.take, &bundle.give)).code(),
            Err(status) => status.code(),
        }
    }

    /// Takes every need and receives every offer in one step: all or nothing.
    /// Answers 0, or why the bag was left as it was.
    #[func(gd_self)]
    pub fn exchange_bundle(
        mut this: Gd<Self>,
        take_names: PackedStringArray,
        take_counts: PackedInt64Array,
        give_names: PackedStringArray,
        give_counts: PackedInt64Array,
    ) -> i64 {
        // What is answered when the bag was not ready, so that no work ran.
        let mut status = BundleStatus::NotReady;
        Self::edit(&mut this, |bag, content| {
            let take = (&take_names, &take_counts);
            status = match Bundle::build(bag, content, take, (&give_names, &give_counts)) {
                Ok(bundle) => BundleStatus::of(bag.exchange(&bundle.take, &bundle.give)),
                Err(status) => status,
            };
            status == BundleStatus::Success
        });
        status.code()
    }
}
