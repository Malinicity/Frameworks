//! Types of values that travel through pins.
//!
//! A type is a small copyable handle. Nominal types carry the identity of the
//! declaration that defines them, so two structures with the same fields stay
//! different types. A collection is parameterized one level deep; a collection
//! of collections is expressed through a structure.

use super::SymbolId;

/// The type of a variable, parameter, result, field or literal.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum DataType {
    Float,
    #[default]
    Integer,
    Boolean,
    Text,
    /// A value of a declared structure.
    Struct(SymbolId),
    /// One of the cases of a declared enumeration.
    Enum(SymbolId),
    /// A reference to an instance of a declared or imported class.
    Object(SymbolId),
    List(Element),
    Set(Key),
    Map(Key, Element),
}

/// What a list holds, or a map stores under its keys.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum Element {
    Float,
    #[default]
    Integer,
    Boolean,
    Text,
    Struct(SymbolId),
    Enum(SymbolId),
    Object(SymbolId),
}

/// What a set holds or a map is keyed by: a type with a total equality and a
/// total order, so stored contents have one canonical form. Floats are not.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum Key {
    Integer,
    Boolean,
    #[default]
    Text,
    Enum(SymbolId),
}

impl Element {
    pub const fn ty(self) -> DataType {
        match self {
            Self::Float => DataType::Float,
            Self::Integer => DataType::Integer,
            Self::Boolean => DataType::Boolean,
            Self::Text => DataType::Text,
            Self::Struct(id) => DataType::Struct(id),
            Self::Enum(id) => DataType::Enum(id),
            Self::Object(id) => DataType::Object(id),
        }
    }

    /// The element form of `ty`. Collections are not elements.
    pub const fn of(ty: DataType) -> Option<Self> {
        match ty {
            DataType::Float => Some(Self::Float),
            DataType::Integer => Some(Self::Integer),
            DataType::Boolean => Some(Self::Boolean),
            DataType::Text => Some(Self::Text),
            DataType::Struct(id) => Some(Self::Struct(id)),
            DataType::Enum(id) => Some(Self::Enum(id)),
            DataType::Object(id) => Some(Self::Object(id)),
            DataType::List(_) | DataType::Set(_) | DataType::Map(..) => None,
        }
    }
}

impl Key {
    pub const fn ty(self) -> DataType {
        match self {
            Self::Integer => DataType::Integer,
            Self::Boolean => DataType::Boolean,
            Self::Text => DataType::Text,
            Self::Enum(id) => DataType::Enum(id),
        }
    }

    pub const fn of(ty: DataType) -> Option<Self> {
        match ty {
            DataType::Integer => Some(Self::Integer),
            DataType::Boolean => Some(Self::Boolean),
            DataType::Text => Some(Self::Text),
            DataType::Enum(id) => Some(Self::Enum(id)),
            _ => None,
        }
    }
}

impl std::fmt::Display for DataType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

impl DataType {
    pub const PRIMITIVE: [Self; 4] = [Self::Float, Self::Integer, Self::Boolean, Self::Text];

    pub const fn value(self) -> ValueType {
        ValueType::Data(self)
    }

    pub const fn is_primitive(self) -> bool {
        matches!(
            self,
            Self::Float | Self::Integer | Self::Boolean | Self::Text
        )
    }

    /// The name of the type family. A nominal type's own name belongs to its
    /// declaration.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Float => "f32",
            Self::Integer => "i64",
            Self::Boolean => "bool",
            Self::Text => "String",
            Self::Struct(_) => "struct",
            Self::Enum(_) => "enum",
            Self::Object(_) => "object",
            Self::List(_) => "list",
            Self::Set(_) => "set",
            Self::Map(..) => "map",
        }
    }

    /// The declarations this type is made of: none, one, or for a map up to
    /// two.
    pub fn nominals(self) -> impl Iterator<Item = SymbolId> {
        let (first, second) = match self {
            Self::Float | Self::Integer | Self::Boolean | Self::Text => (None, None),
            Self::Struct(id) | Self::Enum(id) | Self::Object(id) => (Some(id), None),
            Self::List(element) => (element.ty().nominal(), None),
            Self::Set(key) => (key.ty().nominal(), None),
            Self::Map(key, element) => (key.ty().nominal(), element.ty().nominal()),
        };
        first.into_iter().chain(second)
    }

    const fn nominal(self) -> Option<SymbolId> {
        match self {
            Self::Struct(id) | Self::Enum(id) | Self::Object(id) => Some(id),
            _ => None,
        }
    }

    /// The same type with every declaration identity replaced by `rename`.
    pub fn renamed(self, rename: impl Fn(SymbolId) -> SymbolId) -> Self {
        let element = |element: Element| match element {
            Element::Struct(id) => Element::Struct(rename(id)),
            Element::Enum(id) => Element::Enum(rename(id)),
            Element::Object(id) => Element::Object(rename(id)),
            other => other,
        };
        let key = |key: Key| match key {
            Key::Enum(id) => Key::Enum(rename(id)),
            other => other,
        };
        match self {
            Self::Struct(id) => Self::Struct(rename(id)),
            Self::Enum(id) => Self::Enum(rename(id)),
            Self::Object(id) => Self::Object(rename(id)),
            Self::List(of) => Self::List(element(of)),
            Self::Set(of) => Self::Set(key(of)),
            Self::Map(by, of) => Self::Map(key(by), element(of)),
            other => other,
        }
    }
}

/// What a pin carries. Execution orders effects; the rest is data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueType {
    Execution,
    Data(DataType),
    /// Data whose type is not known, because the declaration that gives it one
    /// is missing. It takes no new connection and converts to no data type.
    Unknown,
}

impl ValueType {
    pub const FLOAT: Self = Self::Data(DataType::Float);
    pub const INTEGER: Self = Self::Data(DataType::Integer);
    pub const BOOLEAN: Self = Self::Data(DataType::Boolean);
    pub const TEXT: Self = Self::Data(DataType::Text);

    pub const fn label(self) -> &'static str {
        match self {
            Self::Execution => "exec",
            Self::Data(ty) => ty.label(),
            Self::Unknown => "unknown",
        }
    }

    /// The data type of this pin. Execution is not data, and an unknown type
    /// is not one of them.
    pub const fn data(self) -> Option<DataType> {
        match self {
            Self::Execution | Self::Unknown => None,
            Self::Data(ty) => Some(ty),
        }
    }
}
