//! The operators the value types of the engine admit.

use super::{Builtin, DataType};

/// An operation between values of the engine. Each one is pure, and faults
/// when a part of its result has no value.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Operator {
    Add,
    Subtract,
    /// Part by part; for a rotation or a transform, one after the other.
    Multiply,
    Divide,
    /// Every part by one number.
    Scale,
    /// Every part divided by one number.
    Reduce,
    Negate,
    /// What a rotation or a transform does to a point.
    Apply,
}

impl Operator {
    pub const ALL: [Self; 8] = [
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Divide,
        Self::Scale,
        Self::Reduce,
        Self::Negate,
        Self::Apply,
    ];

    /// Whether the operation exists for values of `of`.
    pub const fn admits(self, of: Builtin) -> bool {
        match of {
            Builtin::Vector2
            | Builtin::Vector3
            | Builtin::Vector4
            | Builtin::Vector2i
            | Builtin::Vector3i
            | Builtin::Vector4i => !matches!(self, Self::Apply),
            Builtin::Color => matches!(
                self,
                Self::Add | Self::Subtract | Self::Multiply | Self::Scale
            ),
            Builtin::Quaternion
            | Builtin::Basis
            | Builtin::Transform2D
            | Builtin::Transform3D
            | Builtin::Projection => matches!(self, Self::Multiply | Self::Apply),
            _ => false,
        }
    }

    /// The point a value of `of` acts on.
    const fn point(of: Builtin) -> Builtin {
        match of {
            Builtin::Transform2D => Builtin::Vector2,
            Builtin::Projection => Builtin::Vector4,
            _ => Builtin::Vector3,
        }
    }

    /// The type of the second operand. `None` for an operation on one value.
    pub const fn operand(self, of: Builtin) -> Option<DataType> {
        Some(match self {
            Self::Negate => return None,
            Self::Scale | Self::Reduce => match of {
                Builtin::Vector2i | Builtin::Vector3i | Builtin::Vector4i => DataType::Integer,
                _ => DataType::Float,
            },
            Self::Apply => DataType::Builtin(Self::point(of)),
            _ => DataType::Builtin(of),
        })
    }

    /// The type of what it gives.
    pub const fn result(self, of: Builtin) -> Builtin {
        match self {
            Self::Apply => Self::point(of),
            _ => of,
        }
    }

    /// The sign it is written with.
    pub const fn sign(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract | Self::Negate => "−",
            Self::Multiply | Self::Scale | Self::Apply => "×",
            Self::Divide | Self::Reduce => "÷",
        }
    }

    /// The stable word a saved document uses.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::Multiply => "multiply",
            Self::Divide => "divide",
            Self::Scale => "scale",
            Self::Reduce => "reduce",
            Self::Negate => "negate",
            Self::Apply => "apply",
        }
    }
}
