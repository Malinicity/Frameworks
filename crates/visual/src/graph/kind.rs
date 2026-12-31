//! What a node is. Catalog kinds carry their own contract; the others are
//! resolved against the declarations and types they name.

mod about;

use super::send::Audience;
use super::{
    AbilityNode, Builtin, DataType, Flow, Gather, Listen, Operation, Operator, Pin, PinSpec, Refer,
    Relation, Service, Several, SymbolId, ValueType,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    Damage,
    Health,
    Subtract,
    SetHealth,
    Compare,
    Branch,
    Death,
    Print,
    Constant,
    Add,
    Multiply,
    Boolean,
    Delay,
    Reroute,
    /// Routes a connection of one type without changing it. `None` routes
    /// execution.
    Relay(Option<DataType>),
    Function,
    Macro,
    Literal(DataType),
    AddInteger,
    SubtractInteger,
    MultiplyInteger,
    ToFloat,
    /// Quotient of two i64 values; a zero divisor and `MIN / -1` fault.
    DivideInteger,
    /// Remainder of two i64 values; a zero divisor faults, `MIN % -1` is zero.
    RemainderInteger,
    /// Quotient of two f64 values; a zero divisor or a result that is not finite faults.
    Divide,
    /// Remainder of two f64 values; a zero divisor faults.
    Remainder,
    /// Quotient that yields the fallback for a zero divisor (i64).
    DivideOrInteger,
    /// Quotient that yields the fallback for a zero divisor (f64).
    DivideOr,
    /// The lesser of two f64 values.
    Minimum,
    /// The greater of two f64 values.
    Maximum,
    /// An f64 held between two bounds.
    Clamp,
    /// f64 to i64, toward zero; a value that does not fit faults.
    Truncate,
    /// f64 to i64, rounded down; a value that does not fit faults.
    Floor,
    /// f64 to i64, rounded up; a value that does not fit faults.
    Ceiling,
    /// f64 to i64, to the nearest, halves away from zero; a value that does not fit faults.
    Round,
    /// Negates a Boolean.
    Not,
    /// True when both are; B is evaluated only when A is true.
    And,
    /// True when either is; B is evaluated only when A is false.
    Or,
    /// One of two values; only the chosen one is evaluated.
    Select(DataType),
    /// Compares two numbers of the type (`i64` or `f64`).
    Relate(Relation, DataType),
    /// Cancels every continuation this instance has waiting.
    CancelWaits,
    /// Joins two execution paths into one. Continues once per arrival.
    Merge,
    /// Decides which way execution goes, how many times or when.
    Flow(Flow),
    /// Reads the declared variable.
    Get(SymbolId),
    /// Writes the declared variable.
    Set(SymbolId),
    /// Calls the declared function.
    Call(SymbolId),
    /// Calls what the function this node is in replaces, as the same object.
    Parent(SymbolId),
    /// Works on a reference to an object itself.
    Refer(Refer),
    /// A frequent job of a game, over a class when it is about one.
    Service(Service, Option<SymbolId>),
    /// Where the body of the declared function begins.
    Entry(SymbolId),
    /// Where the body of the declared function hands back its results.
    Return(SymbolId),
    /// Builds a value of the declared structure from its fields.
    Make(SymbolId),
    /// Splits a value of the declared structure into its fields.
    Break(SymbolId),
    /// Reads the declared field.
    Field(SymbolId),
    /// Copies a structure value with the declared field replaced.
    With(SymbolId),
    /// Continues through the output of the case a value of the declared
    /// enumeration holds.
    Switch(SymbolId),
    /// Compares two values of the declared enumeration.
    Equal(SymbolId),
    /// An operation over values of one collection type.
    Collection(Operation, DataType),
    /// Goes over a list with the declared pure function.
    Gather(Gather, SymbolId),
    /// Puts together a value from several of one type.
    Several(Several),
    /// The declared function of an object, as a value the engine can call.
    Reference(SymbolId),
    /// Asks the games of others to run the declared function.
    Send(Audience, SymbolId),
    /// A row of a declared table, by its name.
    Row(SymbolId),
    /// The names of the rows of a declared table.
    Rows(SymbolId),
    /// Plays a declared timeline and starts where it says.
    Timeline(SymbolId),
    /// Puts together a value of the engine from its numbers.
    Compose(Builtin),
    /// Gives each number of a value of the engine.
    Decompose(Builtin),
    /// An operator over values of the engine.
    Operate(Operator, Builtin),
    /// Compares two values of one type that is not a number.
    Same(DataType),
    /// Emits the declared signal with the arguments on its inputs.
    Emit(SymbolId),
    /// Where execution begins when the declared signal is received.
    Handler(SymbolId),
    /// Continues when the declared signal of this instance is next emitted. Each
    /// arrival waits for its own emission.
    Await(SymbolId),
    /// Join a signal of an object to a function of another, or undo it.
    Listen(Listen),
    /// One use of the declared macro or collapsed graph.
    Expand(SymbolId),
    /// The input tunnels of the declared macro, inside its body.
    Inputs(SymbolId),
    /// The output tunnels of the declared macro, inside its body.
    Outputs(SymbolId),
    /// A node of a kind this version does not know, kept as its document
    /// states it.
    Unknown(SymbolId),
}

impl Kind {
    /// The nodes of the first catalog that the compiler gives a meaning to.
    pub const OFFERED: [Self; 7] = [
        Self::Subtract,
        Self::Branch,
        Self::Print,
        Self::Add,
        Self::Multiply,
        Self::Delay,
        Self::Reroute,
    ];

    /// The nodes of the first catalog. Those that are not offered are read,
    /// so that a document that has them opens, and are not compiled.
    pub const ALL: [Self; 16] = [
        Self::Damage,
        Self::Health,
        Self::Subtract,
        Self::SetHealth,
        Self::Compare,
        Self::Branch,
        Self::Death,
        Self::Print,
        Self::Constant,
        Self::Add,
        Self::Multiply,
        Self::Boolean,
        Self::Delay,
        Self::Reroute,
        Self::Function,
        Self::Macro,
    ];

    /// Typed literals, operators and flow nodes available in any graph.
    pub const GENERAL: [Self; 42] = [
        Self::Literal(DataType::Integer),
        Self::Literal(DataType::Float),
        Self::Literal(DataType::Boolean),
        Self::Literal(DataType::Text),
        Self::AddInteger,
        Self::SubtractInteger,
        Self::MultiplyInteger,
        Self::DivideInteger,
        Self::RemainderInteger,
        Self::DivideOrInteger,
        Self::Divide,
        Self::Remainder,
        Self::DivideOr,
        Self::Minimum,
        Self::Maximum,
        Self::Clamp,
        Self::ToFloat,
        Self::Truncate,
        Self::Floor,
        Self::Ceiling,
        Self::Round,
        Self::Relate(Relation::Equal, DataType::Integer),
        Self::Relate(Relation::NotEqual, DataType::Integer),
        Self::Relate(Relation::Less, DataType::Integer),
        Self::Relate(Relation::LessOrEqual, DataType::Integer),
        Self::Relate(Relation::Greater, DataType::Integer),
        Self::Relate(Relation::GreaterOrEqual, DataType::Integer),
        Self::Relate(Relation::Equal, DataType::Float),
        Self::Relate(Relation::NotEqual, DataType::Float),
        Self::Relate(Relation::Less, DataType::Float),
        Self::Relate(Relation::LessOrEqual, DataType::Float),
        Self::Relate(Relation::Greater, DataType::Float),
        Self::Relate(Relation::GreaterOrEqual, DataType::Float),
        Self::Not,
        Self::And,
        Self::Or,
        Self::Select(DataType::Integer),
        Self::Select(DataType::Float),
        Self::Select(DataType::Boolean),
        Self::Select(DataType::Text),
        Self::Merge,
        Self::CancelWaits,
    ];

    /// The declaration this kind is about, if it names one. A node whose
    /// declaration is removed is removed with it.
    pub fn symbol(self) -> Option<SymbolId> {
        match self {
            Self::Get(id)
            | Self::Set(id)
            | Self::Call(id)
            | Self::Parent(id)
            | Self::Entry(id)
            | Self::Return(id)
            | Self::Make(id)
            | Self::Break(id)
            | Self::Field(id)
            | Self::With(id)
            | Self::Switch(id)
            | Self::Equal(id)
            | Self::Emit(id)
            | Self::Handler(id)
            | Self::Await(id)
            | Self::Gather(_, id)
            | Self::Reference(id)
            | Self::Send(_, id)
            | Self::Row(id)
            | Self::Rows(id)
            | Self::Timeline(id)
            | Self::Expand(id)
            | Self::Inputs(id)
            | Self::Outputs(id) => Some(id),
            Self::Literal(ty)
            | Self::Collection(_, ty)
            | Self::Relay(Some(ty))
            | Self::Select(ty)
            | Self::Flow(Flow::Each(ty) | Flow::Match(ty, _))
            | Self::Same(ty) => ty.nominals().next(),
            Self::Several(Several::List(of, _)) => of.ty().nominals().next(),
            Self::Refer(refer) => Some(refer.classes().0),
            Self::Service(_, of) => of,
            Self::Listen(link) => Some(link.signal),
            _ => None,
        }
    }

    /// The function this kind runs.
    pub const fn called(self) -> Option<SymbolId> {
        match self {
            Self::Call(id) | Self::Parent(id) | Self::Gather(_, id) => Some(id),
            _ => None,
        }
    }

    /// Every declaration this kind names, directly or through a type.
    pub fn mentions(self) -> impl Iterator<Item = SymbolId> {
        let second = match self {
            Self::Refer(refer) => refer.classes().1,
            Self::Listen(link) => link.method,
            _ => None,
        };
        let (direct, ty) = match self {
            Self::Literal(ty)
            | Self::Collection(_, ty)
            | Self::Relay(Some(ty))
            | Self::Select(ty)
            | Self::Flow(Flow::Each(ty) | Flow::Match(ty, _))
            | Self::Same(ty) => (None, Some(ty)),
            Self::Several(Several::List(of, _)) => (None, Some(of.ty())),
            other => (other.symbol(), None),
        };
        direct
            .into_iter()
            .chain(second)
            .chain(ty.into_iter().flat_map(DataType::nominals))
    }

    /// Whether what follows `out` comes back to this node when it ends.
    pub fn holds(self, out: Pin) -> bool {
        match self {
            Self::Flow(flow) => flow.holds(out),
            Self::Service(service, _) => service.holds(out),
            _ => false,
        }
    }

    /// Whether bodies begin at its outputs, whatever its inputs are told.
    pub const fn begins(self) -> bool {
        matches!(self, Self::Handler(_) | Self::Timeline(_))
            || matches!(self, Self::Service(Service::Ability(AbilityNode::On(_)), _))
    }

    /// Whether some output of this node comes back to it.
    pub const fn returns(self) -> bool {
        match self {
            Self::Flow(flow) => flow.returns(),
            Self::Service(service, _) => service.body().is_some(),
            _ => false,
        }
    }

    /// The type this kind itself is written with.
    pub fn typed(self) -> Option<DataType> {
        match self {
            Self::Literal(ty)
            | Self::Collection(_, ty)
            | Self::Relay(Some(ty))
            | Self::Select(ty)
            | Self::Same(ty)
            | Self::Flow(Flow::Each(ty) | Flow::Match(ty, _))
            | Self::Relate(_, ty) => Some(ty),
            Self::Several(Several::List(of, _)) => Some(of.ty()),
            _ => None,
        }
    }

    /// Whether the ports of this kind come from a document rather than from
    /// the catalog.
    pub fn is_resolved(self) -> bool {
        match self {
            Self::Literal(ty) | Self::Relay(Some(ty)) | Self::Select(ty) => !ty.is_primitive(),
            Self::Collection(..)
            | Self::Compose(_)
            | Self::Decompose(_)
            | Self::Operate(..)
            | Self::Same(_)
            | Self::Flow(_)
            | Self::Several(_)
            | Self::Refer(_)
            | Self::Service(..)
            | Self::Unknown(_) => true,
            other => other.symbol().is_some(),
        }
    }

    /// The same kind with every declaration identity replaced by `rename`.
    pub fn renamed(self, rename: impl Fn(SymbolId) -> SymbolId) -> Self {
        match self {
            Self::Get(id) => Self::Get(rename(id)),
            Self::Set(id) => Self::Set(rename(id)),
            Self::Call(id) => Self::Call(rename(id)),
            Self::Parent(id) => Self::Parent(rename(id)),
            Self::Refer(refer) => Self::Refer(refer.renamed(rename)),
            Self::Service(service, of) => Self::Service(service, of.map(rename)),
            Self::Listen(link) => Self::Listen(link.renamed(rename)),
            Self::Entry(id) => Self::Entry(rename(id)),
            Self::Return(id) => Self::Return(rename(id)),
            Self::Make(id) => Self::Make(rename(id)),
            Self::Break(id) => Self::Break(rename(id)),
            Self::Field(id) => Self::Field(rename(id)),
            Self::With(id) => Self::With(rename(id)),
            Self::Switch(id) => Self::Switch(rename(id)),
            Self::Equal(id) => Self::Equal(rename(id)),
            Self::Emit(id) => Self::Emit(rename(id)),
            Self::Handler(id) => Self::Handler(rename(id)),
            Self::Await(id) => Self::Await(rename(id)),
            Self::Gather(gather, id) => Self::Gather(gather, rename(id)),
            Self::Reference(id) => Self::Reference(rename(id)),
            Self::Send(to, id) => Self::Send(to, rename(id)),
            Self::Row(id) => Self::Row(rename(id)),
            Self::Rows(id) => Self::Rows(rename(id)),
            Self::Timeline(id) => Self::Timeline(rename(id)),
            Self::Several(Several::List(of, count)) => {
                Self::Several(Several::List(of.renamed(&rename), count))
            }
            Self::Expand(id) => Self::Expand(rename(id)),
            Self::Inputs(id) => Self::Inputs(rename(id)),
            Self::Outputs(id) => Self::Outputs(rename(id)),
            Self::Literal(ty) => Self::Literal(ty.renamed(rename)),
            Self::Relay(Some(ty)) => Self::Relay(Some(ty.renamed(rename))),
            Self::Collection(operation, ty) => Self::Collection(operation, ty.renamed(rename)),
            Self::Select(ty) => Self::Select(ty.renamed(rename)),
            Self::Same(ty) => Self::Same(ty.renamed(rename)),
            Self::Flow(Flow::Each(ty)) => Self::Flow(Flow::Each(ty.renamed(rename))),
            other => other,
        }
    }

    pub fn title(self) -> &'static str {
        // Every kind's shared contract carries a static title.
        self.contract().title()
    }

    pub fn inputs(self) -> &'static [PinSpec] {
        self.contract().inputs()
    }

    pub fn outputs(self) -> &'static [PinSpec] {
        self.contract().outputs()
    }

    pub fn input_type(self, pin: Pin) -> Option<ValueType> {
        self.contract().input(pin).map(|spec| spec.ty)
    }

    pub fn output_type(self, pin: Pin) -> Option<ValueType> {
        self.contract().output(pin).map(|spec| spec.ty)
    }
}
