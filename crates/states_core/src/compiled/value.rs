//! A local value of one run of a tree: kept while it runs, saved with it, and
//! typed by what the tree declares it starts as.

use gas_core::identity::EntityId;
use snapshot::{Reader, SnapshotError, Writer};

/// Local values one tree declares.
pub const MAX_VARIABLES: usize = 32;
/// Bytes one value takes in a record, with its place and its kind.
pub(super) const BYTES: usize = 1 + 1 + 3 * 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Flag(bool),
    Whole(i64),
    Number(f64),
    /// A point of the world; its third number is zero in a flat one.
    Place([f64; 3]),
    /// An actor the game names, when it has. Its handle is good only while the
    /// game runs, so no record keeps it.
    Actor(Option<EntityId>),
}

impl Value {
    /// The number a rule compares: a set flag is one, as is a named actor; a
    /// place is none.
    pub fn number(self) -> f64 {
        match self {
            Self::Flag(value) => f64::from(u8::from(value)),
            Self::Whole(value) => value as f64,
            Self::Number(value) => value,
            Self::Place(_) => 0.0,
            Self::Actor(named) => f64::from(u8::from(named.is_some())),
        }
    }

    /// `number` as a value of the same kind as this one. Nothing when the kind
    /// cannot hold it.
    pub fn taking(self, number: f64) -> Option<Self> {
        if !number.is_finite() {
            return None;
        }
        match self {
            Self::Flag(_) if number == 0.0 => Some(Self::Flag(false)),
            Self::Flag(_) if number == 1.0 => Some(Self::Flag(true)),
            Self::Whole(_) if number.fract() == 0.0 && number.abs() < i64::MAX as f64 => {
                Some(Self::Whole(number as i64))
            }
            Self::Number(_) => Some(Self::Number(number)),
            _ => None,
        }
    }

    /// This value with `amount` more. A flag and a place stay as they are.
    pub(super) fn plus(self, amount: f64) -> Self {
        match self {
            Self::Whole(value) => Self::Whole(value.saturating_add(amount as i64)),
            Self::Number(value) => Self::Number((value + amount).clamp(f64::MIN, f64::MAX)),
            other => other,
        }
    }

    pub(super) fn write(self, out: &mut Writer) {
        match self {
            Self::Flag(value) => {
                out.u8(0);
                out.bool(value);
            }
            Self::Whole(value) => {
                out.u8(1);
                out.u64(u64::from_le_bytes(value.to_le_bytes()));
            }
            Self::Number(value) => {
                out.u8(2);
                out.u64(value.to_bits());
            }
            Self::Place(place) => {
                out.u8(3);
                for part in place {
                    out.u64(part.to_bits());
                }
            }
            // Never written: the board leaves actors out of a record.
            Self::Actor(_) => {}
        }
    }

    /// A value of the kind of `declared`.
    pub(super) fn read(from: &mut Reader<'_>, declared: Self) -> Result<Self, SnapshotError> {
        let finite = |from: &mut Reader<'_>| {
            let number = f64::from_bits(from.u64()?);
            number
                .is_finite()
                .then_some(number)
                .ok_or(SnapshotError::Invalid)
        };
        Ok(match (from.u8()?, declared) {
            (0, Self::Flag(_)) => Self::Flag(from.bool()?),
            (1, Self::Whole(_)) => Self::Whole(i64::from_le_bytes(from.u64()?.to_le_bytes())),
            (2, Self::Number(_)) => Self::Number(finite(from)?),
            (3, Self::Place(_)) => Self::Place([finite(from)?, finite(from)?, finite(from)?]),
            _ => return Err(SnapshotError::Invalid),
        })
    }
}
