//! Typed variables: a value says what it is, and a write of another type is refused.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    /// One of the variants of an enum the dialogue declared.
    Choice(u16),
    /// A text the player typed: its place among the session's texts.
    Text(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueError {
    /// No variable of that number.
    Unknown,
    /// The variable holds another type.
    Type,
    /// A float that is not a number.
    NotFinite,
    /// A turn changed more saved variables than it can take back.
    TooMany,
}

impl Value {
    /// Whether a value of `new` may replace this one.
    pub(crate) fn accepts(self, new: Self) -> Result<(), ValueError> {
        if std::mem::discriminant(&self) != std::mem::discriminant(&new) {
            return Err(ValueError::Type);
        }
        match new {
            Value::Float(number) if !number.is_finite() => Err(ValueError::NotFinite),
            _ => Ok(()),
        }
    }
}
