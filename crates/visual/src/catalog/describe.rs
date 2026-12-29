//! What the engine says of each member, in terms a document can hold.

use crate::graph::{DataType, Element, Key, Literal, SymbolId};
use crate::semantic::{Holding, Index, NativeSort, Passing, Receiver, Requirement};

/// The type of a value, with the classes and enumerations it mentions by the
/// names the engine gives them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Type {
    /// A type that mentions no declaration.
    Plain(DataType),
    Object(Box<str>),
    Enumeration(Box<str>),
    List(Box<Type>),
    Map(Box<Type>, Box<Type>),
    /// A value the engine gives no type. The author says which one it is.
    Any,
}

impl Type {
    pub const fn is_collection(&self) -> bool {
        match self {
            Self::List(_) | Self::Map(..) => true,
            Self::Plain(ty) => {
                matches!(ty, DataType::List(_) | DataType::Set(_) | DataType::Map(..))
            }
            Self::Object(_) | Self::Enumeration(_) | Self::Any => false,
        }
    }
}

/// A value that crosses to the engine or back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Slot {
    pub ty: Type,
    pub passing: Passing,
}

/// What the engine uses for a parameter that is left out.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Default {
    /// As the engine writes it.
    pub text: Box<str>,
    /// The same value as a document holds it, when its form is known.
    pub value: Option<Literal>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Parameter {
    pub name: Box<str>,
    pub slot: Slot,
    pub default: Option<Default>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Form {
    Method {
        receiver: Receiver,
        overridable: bool,
        dynamic: bool,
        /// The engine states that the call does not change the object.
        reads: bool,
        inputs: Vec<Parameter>,
        output: Option<Slot>,
    },
    Property {
        getter: Box<str>,
        setter: Box<str>,
        index: Option<Index>,
        slot: Slot,
    },
    Signal {
        parameters: Vec<Parameter>,
    },
    Constant(Literal),
}

/// Why something the engine has cannot be used from a document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unavailable {
    /// The engine does not offer it to other languages, or the binding left
    /// it out.
    Absent,
    /// Its signature has memory addresses.
    Address,
    /// Only for work on other threads, which documents do not do.
    Threads,
    /// Its signature has a type a document cannot state.
    Untyped,
    /// The language has a node of its own that does the same safely.
    Replaced,
    /// It runs or loads code of a scripting language.
    Scripting,
}

impl Unavailable {
    pub const ALL: [Self; 6] = [
        Self::Absent,
        Self::Address,
        Self::Threads,
        Self::Untyped,
        Self::Replaced,
        Self::Scripting,
    ];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Address => "address",
            Self::Threads => "threads",
            Self::Untyped => "untyped",
            Self::Replaced => "replaced",
            Self::Scripting => "scripting",
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::Absent => "The Rust binding does not offer this member.",
            Self::Address => "Its signature uses memory addresses.",
            Self::Threads => "It is only for work on other threads.",
            Self::Untyped => "Its signature uses a type that a document cannot state.",
            Self::Replaced => "Use the node of the language that does the same.",
            Self::Scripting => "It runs or loads code of a scripting language.",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Availability {
    Available,
    /// Only while the project is open in the editor of the engine.
    Editor,
    Unavailable(Unavailable),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub name: Box<str>,
    /// The digest of its signature.
    pub revision: u64,
    pub form: Form,
    pub availability: Availability,
    /// What the engine says it does, in its own markup.
    pub help: Box<str>,
}

impl Entry {
    /// What using it costs each time, when that is more than a call.
    pub fn cost(&self, owner: &Owner) -> Option<&'static str> {
        let script = matches!(owner.sort, NativeSort::Script { .. });
        match &self.form {
            Form::Constant(_) => None,
            _ if script => Some("It is found by its name when the game runs, which allocates."),
            Form::Method { dynamic: true, .. } => {
                Some("It takes any number of values, which allocates on each call.")
            }
            Form::Method {
                output: Some(slot), ..
            } if slot.ty.is_collection() => Some("It makes a new collection on each call."),
            Form::Signal { .. } => Some("Emitting it allocates."),
            Form::Method { .. } | Form::Property { .. } => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Owner {
    pub name: Box<str>,
    pub sort: NativeSort,
    pub holding: Holding,
    /// The classes it inherits from, nearest first.
    pub lineage: Vec<Box<str>>,
    /// The functions a class that extends it must have, its ancestors'
    /// included.
    pub required: Vec<Requirement>,
    /// Whether an instance can be made.
    pub creatable: bool,
    pub availability: Availability,
    pub help: Box<str>,
    /// Ascending by name.
    pub members: Vec<Entry>,
}

impl Owner {
    /// The members called `name`: at most one of each form.
    pub fn named<'o>(&'o self, name: &str) -> impl Iterator<Item = &'o Entry> + use<'o> {
        let first = self.members.partition_point(|entry| &*entry.name < name);
        let rest = self.members.get(first..).map_or(&[][..], |rest| rest);
        let count = rest.iter().take_while(|entry| &*entry.name == name).count();
        rest.iter().take(count)
    }
}

/// An enumeration of the engine: each name once, and each number once.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Domain {
    pub name: Box<str>,
    pub cases: Vec<(Box<str>, i64)>,
}

impl Type {
    /// Visit every class and enumeration this type mentions.
    pub fn mentions(&self, visit: &mut impl FnMut(&Self)) {
        match self {
            Self::Object(_) | Self::Enumeration(_) => visit(self),
            Self::List(of) => of.mentions(visit),
            Self::Map(by, of) => {
                by.mentions(visit);
                of.mentions(visit);
            }
            Self::Plain(_) | Self::Any => {}
        }
    }

    /// This type with the identities a document gives the names it mentions,
    /// and `any` for what the engine does not type. `None` if a name has no
    /// identity, or a document cannot state the type.
    pub fn stated(
        &self,
        any: DataType,
        id_of: &impl Fn(&Self) -> Option<SymbolId>,
    ) -> Option<DataType> {
        Some(match self {
            Self::Plain(ty) => *ty,
            Self::Object(_) => DataType::Object(id_of(self)?),
            Self::Enumeration(_) => DataType::Enum(id_of(self)?),
            Self::List(of) => DataType::List(Element::of(of.stated(any, id_of)?)?),
            Self::Map(by, of) => DataType::Map(
                Key::of(by.stated(DataType::Text, id_of)?)?,
                Element::of(of.stated(any, id_of)?)?,
            ),
            Self::Any => any,
        })
    }

    /// Whether a part of it is for the author to say.
    pub fn is_open(&self) -> bool {
        match self {
            Self::Any => true,
            Self::List(of) => of.is_open(),
            Self::Map(by, of) => by.is_open() || of.is_open(),
            Self::Plain(_) | Self::Object(_) | Self::Enumeration(_) => false,
        }
    }
}

impl Form {
    /// Every value the member takes or gives.
    pub fn slots(&self) -> impl Iterator<Item = &Slot> {
        let (ports, single): (&[Parameter], Option<&Slot>) = match self {
            Self::Method { inputs, output, .. } => (inputs, output.as_ref()),
            Self::Property { slot, .. } => (&[], Some(slot)),
            Self::Signal { parameters } => (parameters, None),
            Self::Constant(_) => (&[], None),
        };
        ports.iter().map(|port| &port.slot).chain(single)
    }
}
