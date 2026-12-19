//! Typed constant data: defaults of declarations and values of literal nodes.
//!
//! A literal always states its type, including the absence of a value. It is
//! authoring data, never evaluated here.

use super::{Builtin, DataType, Element, Key, Parts, SymbolId};
use std::cmp::Ordering;

/// A finite `f64`, compared and stored by its bits so that equal values
/// serialize to equal bytes. Negative zero keeps its sign.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Float(u64);

impl Float {
    pub const ZERO: Self = Self(0.0_f64.to_bits());
    pub const ONE: Self = Self(1.0_f64.to_bits());
    pub const FIVE: Self = Self(5.0_f64.to_bits());

    /// `None` for NaN and the infinities, which no document holds.
    pub fn new(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self(value.to_bits()))
    }

    pub const fn get(self) -> f64 {
        f64::from_bits(self.0)
    }

    /// Whether the nearest single-precision number is finite too.
    pub fn is_single(self) -> bool {
        (self.get() as f32).is_finite()
    }
}

/// Longest admitted text value, in characters.
pub const MAX_TEXT: usize = 4_096;
/// Deepest admitted nesting of records and collections in one value.
pub const MAX_DEPTH: usize = 8;
/// Most values one literal holds, counting itself and everything inside it.
pub const MAX_VALUES: usize = 4_096;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Literal {
    Float(Float),
    Integer(i64),
    Boolean(bool),
    Text(Box<str>),
    /// A declared type with no default value.
    Absent(DataType),
    /// The explicit null reference of a class.
    Null(SymbolId),
    /// The weak reference of a class that names no object.
    Released(SymbolId),
    /// Where a resource of the class is stored. Both are empty for none.
    Stored {
        of: SymbolId,
        uid: Box<str>,
        path: Box<str>,
    },
    /// A value of an engine type.
    Builtin(Builtin, Parts),
    /// One case of an enumeration.
    Case {
        of: SymbolId,
        case: SymbolId,
    },
    /// A structure value. It lists, in ascending field identity, only the
    /// fields that differ from their declared defaults.
    Record {
        of: SymbolId,
        fields: Box<[(SymbolId, Literal)]>,
    },
    List {
        of: Element,
        items: Box<[Literal]>,
    },
    /// Items in ascending key order, without repetition.
    Set {
        of: Key,
        items: Box<[Literal]>,
    },
    /// Entries in ascending key order, without repeated keys.
    Map {
        key: Key,
        of: Element,
        entries: Box<[(Literal, Literal)]>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiteralError {
    Float,
    Integer,
    Boolean,
    TextTooLong,
    TooDeep,
    TooLarge,
    /// A value inside a collection or record is not of the declared type.
    Mismatch,
    /// Keys, items or fields are repeated or not in canonical order.
    Order,
    /// The parts of an engine value are not the ones its type has.
    Parts,
    /// Only primitive values are read from a single line of text.
    Structured,
}

impl LiteralError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Float => "Enter a finite number, such as 1.5.",
            Self::Integer => "Enter a whole number within the i64 range.",
            Self::Boolean => "Enter true or false.",
            Self::TextTooLong => "Text values are limited to 4096 characters.",
            Self::TooDeep => "A value nests at most 8 levels.",
            Self::TooLarge => "A value holds at most 4096 elements.",
            Self::Mismatch => "A value inside does not have the declared type.",
            Self::Order => "Keys and fields must be unique.",
            Self::Parts => {
                "An engine value has the wrong number of parts, or one the engine cannot hold."
            }
            Self::Structured => "Write it in the form it is shown, such as (1, 2) or [1, 2].",
        }
    }
}

/// The order of two values of one key type. Other values do not compare.
pub fn key_order(first: &Literal, second: &Literal) -> Option<Ordering> {
    match (first, second) {
        (Literal::Integer(a), Literal::Integer(b)) => Some(a.cmp(b)),
        (Literal::Boolean(a), Literal::Boolean(b)) => Some(a.cmp(b)),
        (Literal::Text(a), Literal::Text(b)) => Some(a.cmp(b)),
        (Literal::Case { case: a, .. }, Literal::Case { case: b, .. }) => Some(a.cmp(b)),
        (Literal::Builtin(a, Parts::Text(one)), Literal::Builtin(b, Parts::Text(other)))
            if a == b =>
        {
            Some(one.cmp(other))
        }
        (Literal::Builtin(a, Parts::Wholes(one)), Literal::Builtin(b, Parts::Wholes(other)))
            if a == b =>
        {
            Some(one.cmp(other))
        }
        _ => None,
    }
}

fn ascending<'a>(mut keys: impl Iterator<Item = &'a Literal>) -> bool {
    let Some(mut previous) = keys.next() else {
        return true;
    };
    for key in keys {
        if key_order(previous, key) != Some(Ordering::Less) {
            return false;
        }
        previous = key;
    }
    true
}

impl Literal {
    /// The value a new declaration of `ty` starts with. A type without a
    /// finite natural value starts without a default: nothing is invented.
    pub fn default_of(ty: DataType) -> Self {
        match ty {
            DataType::Float => Self::Float(Float::default()),
            DataType::Integer => Self::Integer(0),
            DataType::Boolean => Self::Boolean(false),
            DataType::Text => Self::Text(Box::default()),
            DataType::Struct(of) => Self::Record {
                of,
                fields: Box::default(),
            },
            DataType::Enum(_) | DataType::Object(_) => Self::Absent(ty),
            DataType::Weak(of) => Self::Released(of),
            DataType::Stored(of) => Self::Stored {
                of,
                uid: Box::default(),
                path: Box::default(),
            },
            DataType::Builtin(of) => Self::Builtin(of, of.start()),
            DataType::List(of) => Self::List {
                of,
                items: Box::default(),
            },
            DataType::Set(of) => Self::Set {
                of,
                items: Box::default(),
            },
            DataType::Map(key, of) => Self::Map {
                key,
                of,
                entries: Box::default(),
            },
        }
    }

    /// The same value with every declaration identity replaced by `rename`.
    pub fn renamed(&self, rename: &impl Fn(SymbolId) -> SymbolId) -> Self {
        let inner = |items: &[Self]| items.iter().map(|item| item.renamed(rename)).collect();
        match self {
            Self::Float(_)
            | Self::Integer(_)
            | Self::Boolean(_)
            | Self::Text(_)
            | Self::Builtin(..) => self.clone(),
            Self::Absent(ty) => Self::Absent(ty.renamed(rename)),
            Self::Null(class) => Self::Null(rename(*class)),
            Self::Released(class) => Self::Released(rename(*class)),
            Self::Stored { of, uid, path } => Self::Stored {
                of: rename(*of),
                uid: uid.clone(),
                path: path.clone(),
            },
            Self::Case { of, case } => Self::Case {
                of: rename(*of),
                case: rename(*case),
            },
            Self::Record { of, fields } => {
                let mut fields: Vec<_> = fields
                    .iter()
                    .map(|(id, held)| (rename(*id), held.renamed(rename)))
                    .collect();
                fields.sort_by_key(|(id, _)| *id);
                Self::Record {
                    of: rename(*of),
                    fields: fields.into_boxed_slice(),
                }
            }
            Self::List { of, items } => Self::List {
                of: of.renamed(rename),
                items: inner(items),
            },
            Self::Set { of, items } => Self::Set {
                of: of.renamed(rename),
                items: inner(items),
            },
            Self::Map { key, of, entries } => Self::Map {
                key: key.renamed(rename),
                of: of.renamed(rename),
                entries: entries
                    .iter()
                    .map(|(at, held)| (at.renamed(rename), held.renamed(rename)))
                    .collect(),
            },
        }
    }

    pub const fn data_type(&self) -> DataType {
        match self {
            Self::Float(_) => DataType::Float,
            Self::Integer(_) => DataType::Integer,
            Self::Boolean(_) => DataType::Boolean,
            Self::Text(_) => DataType::Text,
            Self::Absent(ty) => *ty,
            Self::Null(class) => DataType::Object(*class),
            Self::Released(class) => DataType::Weak(*class),
            Self::Stored { of, .. } => DataType::Stored(*of),
            Self::Builtin(of, _) => DataType::Builtin(*of),
            Self::Case { of, .. } => DataType::Enum(*of),
            Self::Record { of, .. } => DataType::Struct(*of),
            Self::List { of, .. } => DataType::List(*of),
            Self::Set { of, .. } => DataType::Set(*of),
            Self::Map { key, of, .. } => DataType::Map(*key, *of),
        }
    }

    /// Whether this value, or anything inside it, is of a type that `test`
    /// admits.
    pub(crate) fn has_type(&self, test: &impl Fn(DataType) -> bool) -> bool {
        let inside = |items: &[Self]| items.iter().any(|held| held.has_type(test));
        test(self.data_type())
            || match self {
                Self::Record { fields, .. } => fields.iter().any(|(_, held)| held.has_type(test)),
                Self::List { items, .. } | Self::Set { items, .. } => inside(items),
                Self::Map { entries, .. } => entries
                    .iter()
                    .any(|(at, held)| at.has_type(test) || held.has_type(test)),
                _ => false,
            }
    }

    /// Whether this value, or anything inside it, is a collection that holds
    /// collections.
    pub(crate) fn nests(&self) -> bool {
        self.has_type(&DataType::nests)
    }

    /// Whether this is a primitive value, which every schema can hold.
    pub const fn is_scalar(&self) -> bool {
        matches!(
            self,
            Self::Float(_) | Self::Integer(_) | Self::Boolean(_) | Self::Text(_)
        )
    }

    /// Whether this value is well formed on its own: bounded, homogeneous and
    /// in canonical order. Whether the declarations it names exist is checked
    /// against a symbol table. A value can be built directly, so every
    /// boundary that stores one asks here.
    pub fn admit(&self) -> Result<(), LiteralError> {
        let mut left = MAX_VALUES;
        self.admit_within(MAX_DEPTH, &mut left)
    }

    fn admit_within(&self, depth: usize, left: &mut usize) -> Result<(), LiteralError> {
        *left = left.checked_sub(1).ok_or(LiteralError::TooLarge)?;
        let inner = || depth.checked_sub(1).ok_or(LiteralError::TooDeep);
        match self {
            Self::Text(text) => admit_text(text),
            Self::Float(_)
            | Self::Integer(_)
            | Self::Boolean(_)
            | Self::Absent(_)
            | Self::Null(_)
            | Self::Released(_)
            | Self::Case { .. } => Ok(()),
            Self::Stored { uid, path, .. } => {
                admit_text(uid)?;
                admit_text(path)
            }
            Self::Builtin(of, parts) if of.admits(parts) => Ok(()),
            Self::Builtin(..) => Err(LiteralError::Parts),
            Self::Record { fields, .. } => {
                if !fields.is_sorted_by(|(a, _), (b, _)| a < b) {
                    return Err(LiteralError::Order);
                }
                let depth = inner()?;
                for (_, value) in fields {
                    value.admit_within(depth, left)?;
                }
                Ok(())
            }
            Self::List { of, items } => {
                let depth = inner()?;
                for item in items {
                    item.admit_element(of.ty(), depth, left)?;
                }
                Ok(())
            }
            Self::Set { of, items } => {
                let depth = inner()?;
                for item in items {
                    item.admit_element(of.ty(), depth, left)?;
                }
                if ascending(items.iter()) {
                    Ok(())
                } else {
                    Err(LiteralError::Order)
                }
            }
            Self::Map { key, of, entries } => {
                let depth = inner()?;
                for (at, value) in entries {
                    at.admit_element(key.ty(), depth, left)?;
                    value.admit_element(of.ty(), depth, left)?;
                }
                if ascending(entries.iter().map(|(at, _)| at)) {
                    Ok(())
                } else {
                    Err(LiteralError::Order)
                }
            }
        }
    }

    fn admit_element(
        &self,
        ty: DataType,
        depth: usize,
        left: &mut usize,
    ) -> Result<(), LiteralError> {
        if self.data_type() != ty || matches!(self, Self::Absent(_)) {
            return Err(LiteralError::Mismatch);
        }
        self.admit_within(depth, left)
    }

    /// Read a primitive value of `ty` as typed at an editing boundary or
    /// stored in a document. Text is taken verbatim; the other types ignore
    /// outer spaces.
    pub fn parse(ty: DataType, text: &str) -> Result<Self, LiteralError> {
        match ty {
            DataType::Float => text
                .trim()
                .parse()
                .ok()
                .and_then(Float::new)
                .map(Self::Float)
                .ok_or(LiteralError::Float),
            DataType::Integer => text
                .trim()
                .parse()
                .map(Self::Integer)
                .map_err(|_| LiteralError::Integer),
            DataType::Boolean => text
                .trim()
                .parse()
                .map(Self::Boolean)
                .map_err(|_| LiteralError::Boolean),
            DataType::Text => {
                admit_text(text)?;
                Ok(Self::Text(text.into()))
            }
            _ => Err(LiteralError::Structured),
        }
    }

    /// The text that [`Literal::parse`] reads back as this same primitive
    /// value. Structured values are described by their declarations; this
    /// yields nothing for them.
    pub fn text(&self) -> String {
        match self {
            Self::Float(value) => value.get().to_string(),
            Self::Integer(value) => value.to_string(),
            Self::Boolean(value) => value.to_string(),
            Self::Text(value) => String::from(&**value),
            _ => String::new(),
        }
    }

    /// What tells one value from another at a glance. A value made of
    /// declarations gives nothing: their names are not known here.
    pub fn brief(&self) -> String {
        match self {
            Self::Null(_) | Self::Released(_) => String::from("null"),
            Self::Stored { uid, path, .. } => {
                String::from(if path.is_empty() { &**uid } else { &**path })
            }
            Self::Builtin(_, parts) => parts.text(),
            other => other.text(),
        }
    }
}

fn admit_text(text: &str) -> Result<(), LiteralError> {
    if text.chars().count() <= MAX_TEXT {
        Ok(())
    } else {
        Err(LiteralError::TextTooLong)
    }
}
