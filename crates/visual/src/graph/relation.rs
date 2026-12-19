//! How two numbers are compared by a catalog node.

/// The six ways to compare two values of one numeric type. Comparing is total:
/// every value of `i64` and every finite value of `f64` is ordered, and
/// `-0.0` equals `+0.0` (ADR decision 3).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Relation {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Relation {
    pub const ALL: [Self; 6] = [
        Self::Equal,
        Self::NotEqual,
        Self::Less,
        Self::LessOrEqual,
        Self::Greater,
        Self::GreaterOrEqual,
    ];

    /// The sign this comparison is written with.
    pub const fn sign(self) -> &'static str {
        match self {
            Self::Equal => "=",
            Self::NotEqual => "≠",
            Self::Less => "<",
            Self::LessOrEqual => "≤",
            Self::Greater => ">",
            Self::GreaterOrEqual => "≥",
        }
    }

    /// The stable word a saved document uses.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::NotEqual => "not-equal",
            Self::Less => "less",
            Self::LessOrEqual => "less-equal",
            Self::Greater => "greater",
            Self::GreaterOrEqual => "greater-equal",
        }
    }
}
