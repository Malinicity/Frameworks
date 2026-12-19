//! Types of values that travel through pins.
//!
//! A type is a small copyable handle. Nominal types carry the identity of the
//! declaration that defines them, so two structures with the same fields stay
//! different types. A list holds, and a map stores, values of any type, other
//! collections included, up to [`MAX_COLLECTIONS`] collections inside one
//! another.

use super::{Builtin, SymbolId};

/// Most collections one type holds inside one another, counting itself.
pub const MAX_COLLECTIONS: usize = 4;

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
    /// A reference to an instance of a declared, imported or native class.
    Object(SymbolId),
    /// A reference that does not keep its object alive and is asked for it.
    Weak(SymbolId),
    /// Where a resource of the class is stored, not yet loaded.
    Stored(SymbolId),
    /// A value type of the engine.
    Builtin(Builtin),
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
    Weak(SymbolId),
    Stored(SymbolId),
    Builtin(Builtin),
    /// Another collection.
    Nested(Nested),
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
    /// One of the engine types that [`Builtin::is_key`] admits.
    Builtin(Builtin),
}

/// A collection held by another one. It is kept flat, so that a type stays a
/// copyable handle: the lists and maps from the outside in, then what the
/// innermost of them holds. [`Element::of`] is the only way to make one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Nested {
    around: [Option<Around>; MAX_COLLECTIONS - 1],
    innermost: Innermost,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Around {
    List,
    Map(Key),
}

/// Where a nested type ends: a single value, or a set, which holds only keys.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Innermost {
    Float,
    Integer,
    Boolean,
    Text,
    Struct(SymbolId),
    Enum(SymbolId),
    Object(SymbolId),
    Weak(SymbolId),
    Stored(SymbolId),
    Builtin(Builtin),
    Set(Key),
}

impl Nested {
    const fn ty(self) -> DataType {
        let [outer, second, third] = self.around;
        match outer {
            Some(Around::List) => DataType::List(self.held(second, third)),
            Some(Around::Map(by)) => DataType::Map(by, self.held(second, third)),
            None => self.innermost.ty(),
        }
    }

    /// What the outermost list or map holds, given the layers below it.
    const fn held(self, second: Option<Around>, third: Option<Around>) -> Element {
        match (second, self.innermost) {
            (None, Innermost::Float) => Element::Float,
            (None, Innermost::Integer) => Element::Integer,
            (None, Innermost::Boolean) => Element::Boolean,
            (None, Innermost::Text) => Element::Text,
            (None, Innermost::Struct(id)) => Element::Struct(id),
            (None, Innermost::Enum(id)) => Element::Enum(id),
            (None, Innermost::Object(id)) => Element::Object(id),
            (None, Innermost::Weak(id)) => Element::Weak(id),
            (None, Innermost::Stored(id)) => Element::Stored(id),
            (None, Innermost::Builtin(of)) => Element::Builtin(of),
            _ => Element::Nested(Self {
                around: [second, third, None],
                innermost: self.innermost,
            }),
        }
    }

    /// `ty` as something another collection can hold. `None` for a type that
    /// is not a collection, or that already holds as many as fit.
    const fn of(ty: DataType) -> Option<Self> {
        let (outer, held) = match ty {
            DataType::List(of) => (Around::List, of),
            DataType::Map(by, of) => (Around::Map(by), of),
            DataType::Set(by) => {
                return Some(Self {
                    around: [None; MAX_COLLECTIONS - 1],
                    innermost: Innermost::Set(by),
                });
            }
            _ => return None,
        };
        let innermost = match held {
            Element::Float => Innermost::Float,
            Element::Integer => Innermost::Integer,
            Element::Boolean => Innermost::Boolean,
            Element::Text => Innermost::Text,
            Element::Struct(id) => Innermost::Struct(id),
            Element::Enum(id) => Innermost::Enum(id),
            Element::Object(id) => Innermost::Object(id),
            Element::Weak(id) => Innermost::Weak(id),
            Element::Stored(id) => Innermost::Stored(id),
            Element::Builtin(of) => Innermost::Builtin(of),
            Element::Nested(inner) => return inner.inside(outer),
        };
        Some(Self {
            around: [Some(outer), None, None],
            innermost,
        })
    }

    /// This collection inside one more list or map, if that still leaves room
    /// for the collection that will hold the result.
    const fn inside(self, outer: Around) -> Option<Self> {
        let [first, second, last] = self.around;
        let ends_in_a_set = matches!(self.innermost, Innermost::Set(_));
        if last.is_some() || (second.is_some() && ends_in_a_set) {
            return None;
        }
        Some(Self {
            around: [Some(outer), first, second],
            innermost: self.innermost,
        })
    }

    fn renamed(self, rename: &impl Fn(SymbolId) -> SymbolId) -> Self {
        let around = self.around.map(|layer| match layer {
            Some(Around::Map(by)) => Some(Around::Map(by.renamed(rename))),
            other => other,
        });
        let innermost = match self.innermost {
            Innermost::Struct(id) => Innermost::Struct(rename(id)),
            Innermost::Enum(id) => Innermost::Enum(rename(id)),
            Innermost::Object(id) => Innermost::Object(rename(id)),
            Innermost::Weak(id) => Innermost::Weak(rename(id)),
            Innermost::Stored(id) => Innermost::Stored(rename(id)),
            Innermost::Set(by) => Innermost::Set(by.renamed(rename)),
            other => other,
        };
        Self { around, innermost }
    }
}

impl Innermost {
    const fn ty(self) -> DataType {
        match self {
            Self::Float => DataType::Float,
            Self::Integer => DataType::Integer,
            Self::Boolean => DataType::Boolean,
            Self::Text => DataType::Text,
            Self::Struct(id) => DataType::Struct(id),
            Self::Enum(id) => DataType::Enum(id),
            Self::Object(id) => DataType::Object(id),
            Self::Weak(id) => DataType::Weak(id),
            Self::Stored(id) => DataType::Stored(id),
            Self::Builtin(of) => DataType::Builtin(of),
            Self::Set(by) => DataType::Set(by),
        }
    }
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
            Self::Weak(id) => DataType::Weak(id),
            Self::Stored(id) => DataType::Stored(id),
            Self::Builtin(of) => DataType::Builtin(of),
            Self::Nested(collection) => collection.ty(),
        }
    }

    /// The element form of `ty`. A collection that already holds as many
    /// collections as a type may has none.
    pub const fn of(ty: DataType) -> Option<Self> {
        match ty {
            DataType::Float => Some(Self::Float),
            DataType::Integer => Some(Self::Integer),
            DataType::Boolean => Some(Self::Boolean),
            DataType::Text => Some(Self::Text),
            DataType::Struct(id) => Some(Self::Struct(id)),
            DataType::Enum(id) => Some(Self::Enum(id)),
            DataType::Object(id) => Some(Self::Object(id)),
            DataType::Weak(id) => Some(Self::Weak(id)),
            DataType::Stored(id) => Some(Self::Stored(id)),
            DataType::Builtin(of) => Some(Self::Builtin(of)),
            DataType::List(_) | DataType::Set(_) | DataType::Map(..) => match Nested::of(ty) {
                Some(collection) => Some(Self::Nested(collection)),
                None => None,
            },
        }
    }

    pub(crate) fn renamed(self, rename: &impl Fn(SymbolId) -> SymbolId) -> Self {
        match self {
            Self::Struct(id) => Self::Struct(rename(id)),
            Self::Enum(id) => Self::Enum(rename(id)),
            Self::Object(id) => Self::Object(rename(id)),
            Self::Weak(id) => Self::Weak(rename(id)),
            Self::Stored(id) => Self::Stored(rename(id)),
            Self::Nested(collection) => Self::Nested(collection.renamed(rename)),
            other => other,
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
            Self::Builtin(of) => DataType::Builtin(of),
        }
    }

    pub const fn of(ty: DataType) -> Option<Self> {
        match ty {
            DataType::Integer => Some(Self::Integer),
            DataType::Boolean => Some(Self::Boolean),
            DataType::Text => Some(Self::Text),
            DataType::Enum(id) => Some(Self::Enum(id)),
            DataType::Builtin(of) if of.is_key() => Some(Self::Builtin(of)),
            _ => None,
        }
    }

    pub(crate) fn renamed(self, rename: &impl Fn(SymbolId) -> SymbolId) -> Self {
        match self {
            Self::Enum(id) => Self::Enum(rename(id)),
            other => other,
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

    /// Whether this is a collection that holds collections.
    pub const fn nests(self) -> bool {
        matches!(
            self,
            Self::List(Element::Nested(_)) | Self::Map(_, Element::Nested(_))
        )
    }

    /// Whether `part` is this type or is held somewhere in it.
    pub fn mentions(self, part: Self) -> bool {
        self == part
            || match self {
                Self::List(of) => of.ty().mentions(part),
                Self::Set(by) => by.ty() == part,
                Self::Map(by, of) => by.ty() == part || of.ty().mentions(part),
                _ => false,
            }
    }

    /// Whether this type, or one it holds, is stated in the terms of the engine.
    pub fn is_engine(self) -> bool {
        match self {
            Self::Weak(_) | Self::Stored(_) | Self::Builtin(_) => true,
            Self::List(of) => of.ty().is_engine(),
            Self::Set(by) => by.ty().is_engine(),
            Self::Map(by, of) => by.ty().is_engine() || of.ty().is_engine(),
            _ => false,
        }
    }

    /// The name of the type family. A nominal type's own name belongs to its
    /// declaration.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Float => "f64",
            Self::Integer => "i64",
            Self::Boolean => "bool",
            Self::Text => "String",
            Self::Struct(_) => "struct",
            Self::Enum(_) => "enum",
            Self::Object(_) => "object",
            Self::Weak(_) => "weak",
            Self::Stored(_) => "stored",
            Self::Builtin(of) => of.label(),
            Self::List(_) => "list",
            Self::Set(_) => "set",
            Self::Map(..) => "map",
        }
    }

    /// The declarations this type is made of, from the outside in: the keys
    /// of its maps, then what the innermost collection holds.
    pub fn nominals(self) -> impl Iterator<Item = SymbolId> {
        let mut found = [None; MAX_COLLECTIONS + 1];
        let mut slots = found.iter_mut();
        let mut rest = Some(self);
        while let Some(ty) = rest {
            let (named, held) = match ty {
                Self::List(of) => (None, Some(of.ty())),
                Self::Set(by) => (by.ty().nominal(), None),
                Self::Map(by, of) => (by.ty().nominal(), Some(of.ty())),
                single => (single.nominal(), None),
            };
            if let Some(id) = named
                && let Some(slot) = slots.next()
            {
                *slot = Some(id);
            }
            rest = held;
        }
        found.into_iter().flatten()
    }

    const fn nominal(self) -> Option<SymbolId> {
        match self {
            Self::Struct(id)
            | Self::Enum(id)
            | Self::Object(id)
            | Self::Weak(id)
            | Self::Stored(id) => Some(id),
            _ => None,
        }
    }

    /// The same type with every declaration identity replaced by `rename`.
    pub fn renamed(self, rename: impl Fn(SymbolId) -> SymbolId) -> Self {
        match self {
            Self::Struct(id) => Self::Struct(rename(id)),
            Self::Enum(id) => Self::Enum(rename(id)),
            Self::Object(id) => Self::Object(rename(id)),
            Self::Weak(id) => Self::Weak(rename(id)),
            Self::Stored(id) => Self::Stored(rename(id)),
            Self::List(of) => Self::List(of.renamed(&rename)),
            Self::Set(by) => Self::Set(by.renamed(&rename)),
            Self::Map(by, of) => Self::Map(by.renamed(&rename), of.renamed(&rename)),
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
