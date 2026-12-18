//! What a node is. Catalog kinds carry their own contract; the others are
//! resolved against the declarations and types they name.

use super::{DataType, Operation, Pin, PinSpec, Relation, SymbolId, ValueType};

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
    /// Quotient of two f32 values; a zero divisor or a result that is not finite faults.
    Divide,
    /// Remainder of two f32 values; a zero divisor faults.
    Remainder,
    /// Quotient that yields the fallback for a zero divisor (i64).
    DivideOrInteger,
    /// Quotient that yields the fallback for a zero divisor (f32).
    DivideOr,
    /// f32 to i64, toward zero; a value that does not fit faults.
    Truncate,
    /// f32 to i64, rounded down; a value that does not fit faults.
    Floor,
    /// f32 to i64, rounded up; a value that does not fit faults.
    Ceiling,
    /// f32 to i64, to the nearest, halves away from zero; a value that does not fit faults.
    Round,
    /// Negates a Boolean.
    Not,
    /// True when both are; B is evaluated only when A is true.
    And,
    /// True when either is; B is evaluated only when A is false.
    Or,
    /// One of two values; only the chosen one is evaluated. Primitive types only.
    Select(DataType),
    /// Compares two numbers of the type (`i64` or `f32`).
    Relate(Relation, DataType),
    /// Cancels every continuation this instance has waiting.
    CancelWaits,
    /// Joins two execution paths into one. Continues once per arrival.
    Merge,
    /// Reads the declared variable.
    Get(SymbolId),
    /// Writes the declared variable.
    Set(SymbolId),
    /// Calls the declared function.
    Call(SymbolId),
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
    /// Emits the declared signal with the arguments on its inputs.
    Emit(SymbolId),
    /// Where execution begins when the declared signal is received.
    Handler(SymbolId),
    /// Continues when the declared signal of this instance is next emitted. Each
    /// arrival waits for its own emission.
    Await(SymbolId),
    /// One use of the declared macro or collapsed graph.
    Expand(SymbolId),
    /// The input tunnels of the declared macro, inside its body.
    Inputs(SymbolId),
    /// The output tunnels of the declared macro, inside its body.
    Outputs(SymbolId),
}

impl Kind {
    /// The nodes of the sample catalog.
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
    pub const GENERAL: [Self; 39] = [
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
            | Self::Expand(id)
            | Self::Inputs(id)
            | Self::Outputs(id) => Some(id),
            Self::Literal(ty) | Self::Collection(_, ty) | Self::Relay(Some(ty)) => {
                ty.nominals().next()
            }
            _ => None,
        }
    }

    /// Every declaration this kind names, directly or through a type.
    pub fn mentions(self) -> impl Iterator<Item = SymbolId> {
        let (direct, ty) = match self {
            Self::Literal(ty) | Self::Collection(_, ty) | Self::Relay(Some(ty)) => (None, Some(ty)),
            other => (other.symbol(), None),
        };
        direct
            .into_iter()
            .chain(ty.into_iter().flat_map(DataType::nominals))
    }

    /// Whether the ports of this kind come from a document rather than from
    /// the catalog.
    pub fn is_resolved(self) -> bool {
        match self {
            Self::Literal(ty) | Self::Relay(Some(ty)) => !ty.is_primitive(),
            Self::Collection(..) => true,
            other => other.symbol().is_some(),
        }
    }

    /// The same kind with every declaration identity replaced by `rename`.
    pub fn renamed(self, rename: impl Fn(SymbolId) -> SymbolId) -> Self {
        match self {
            Self::Get(id) => Self::Get(rename(id)),
            Self::Set(id) => Self::Set(rename(id)),
            Self::Call(id) => Self::Call(rename(id)),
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
            Self::Expand(id) => Self::Expand(rename(id)),
            Self::Inputs(id) => Self::Inputs(rename(id)),
            Self::Outputs(id) => Self::Outputs(rename(id)),
            Self::Literal(ty) => Self::Literal(ty.renamed(rename)),
            Self::Relay(Some(ty)) => Self::Relay(Some(ty.renamed(rename))),
            Self::Collection(operation, ty) => Self::Collection(operation, ty.renamed(rename)),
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

    pub const fn category(self) -> &'static str {
        match self {
            Self::Damage | Self::Handler(_) => "Event",
            Self::Health => "Variable",
            Self::Subtract | Self::Add | Self::Multiply | Self::Constant => "Math",
            Self::AddInteger
            | Self::SubtractInteger
            | Self::MultiplyInteger
            | Self::DivideInteger
            | Self::RemainderInteger
            | Self::Divide
            | Self::Remainder
            | Self::DivideOrInteger
            | Self::DivideOr => "Math",
            Self::Truncate | Self::Floor | Self::Ceiling | Self::Round => "Conversion",
            Self::Not | Self::And | Self::Or | Self::Select(_) | Self::Relate(..) => "Logic",
            Self::CancelWaits => "Async",
            Self::ToFloat => "Conversion",
            Self::Literal(_) => "Literal",
            Self::SetHealth | Self::Death | Self::Function => "Function",
            Self::Compare | Self::Boolean => "Logic",
            Self::Branch | Self::Merge => "Flow",
            Self::Print => "Debug",
            Self::Delay => "Async",
            Self::Reroute | Self::Relay(_) => "Layout",
            Self::Macro | Self::Expand(_) | Self::Inputs(_) | Self::Outputs(_) => "Macro",
            Self::Get(_) | Self::Set(_) => "Variable",
            Self::Call(_) | Self::Entry(_) | Self::Return(_) => "Function",
            Self::Make(_) | Self::Break(_) | Self::Field(_) | Self::With(_) => "Structure",
            Self::Switch(_) | Self::Equal(_) => "Enumeration",
            Self::Collection(..) => "Collection",
            Self::Emit(_) => "Signal",
            Self::Await(_) => "Async",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Damage => "Entry point for the damage-received event.",
            Self::Health => "Reads the current character health as an f32 value.",
            Self::Subtract => "Subtracts B from A. Evaluated on demand through its data output.",
            Self::SetHealth => "Sets the character health and continues execution.",
            Self::Compare => "Compares A with B and returns a Boolean.",
            Self::Branch => "Executes the True or False output according to the Boolean condition.",
            Self::Death => "Invokes the character death handler.",
            Self::Print => "Writes a message and continues execution.",
            Self::Constant => "Provides a typed floating-point literal.",
            Self::Add => "Adds A and B.",
            Self::Multiply => "Multiplies A by B.",
            Self::Boolean => "Provides a Boolean literal.",
            Self::Delay => "Continues execution after the given seconds.",
            Self::Reroute | Self::Relay(_) => "Routes a connection without changing its value.",
            Self::Function => "Sample function node. It is not a call to a declared function.",
            Self::Macro => "Sample macro node. It is not a use of a declared macro.",
            Self::Literal(_) => "A constant value of the shown type.",
            Self::AddInteger => "Adds two i64 values.",
            Self::SubtractInteger => "Subtracts B from A, both i64.",
            Self::MultiplyInteger => "Multiplies two i64 values.",
            Self::DivideInteger => {
                "Divides A by B, rounding toward zero. Faults when B is zero or the result overflows."
            }
            Self::RemainderInteger => {
                "Remainder of A divided by B, with the sign of A. Faults when B is zero."
            }
            Self::Divide => "Divides A by B. Faults when B is zero or the result is not finite.",
            Self::Remainder => {
                "Remainder of A divided by B, with the sign of A. Faults when B is zero."
            }
            Self::DivideOrInteger => {
                "Divides A by B; gives Fallback when B is zero. Faults only on overflow."
            }
            Self::DivideOr => {
                "Divides A by B; gives Fallback when B is zero. Faults only when the result is not finite."
            }
            Self::Truncate => "Converts an f32 to i64, toward zero. Faults when it does not fit.",
            Self::Floor => "Converts an f32 to i64, rounding down. Faults when it does not fit.",
            Self::Ceiling => "Converts an f32 to i64, rounding up. Faults when it does not fit.",
            Self::Round => {
                "Converts an f32 to i64, to the nearest, halves away from zero. Faults when it does not fit."
            }
            Self::Not => "True when the Boolean is false.",
            Self::And => "True when A and B are. B is evaluated only when A is true.",
            Self::Or => "True when A or B is. B is evaluated only when A is false.",
            Self::Select(_) => {
                "Gives True or False according to the condition. Only the chosen one is evaluated."
            }
            Self::Relate(..) => "Compares A with B and gives a Boolean.",
            Self::CancelWaits => {
                "Cancels every continuation this instance has waiting, then continues."
            }
            Self::ToFloat => "Converts an i64 to f32. Large magnitudes lose precision.",
            Self::Merge => "Continues when execution arrives through either input.",
            Self::Get(_) => "Reads a declared variable.",
            Self::Set(_) => "Writes a declared variable and continues execution.",
            Self::Call(_) => "Calls a declared function with the arguments on its inputs.",
            Self::Entry(_) => "Starts the body of the function and provides its parameters.",
            Self::Return(_) => "Ends the function and hands back its results.",
            Self::Make(_) => "Builds a value of the structure from one value per field.",
            Self::Break(_) => "Provides each field of a structure value on its own output.",
            Self::Field(_) => "Reads one field of a structure value.",
            Self::With(_) => "Copies a structure value with one field replaced.",
            Self::Switch(_) => "Continues through the output of the case the value holds.",
            Self::Equal(_) => "True when both values hold the same case.",
            Self::Collection(..) => {
                "Produces a result from a collection value without changing it."
            }
            Self::Emit(_) => "Emits a declared signal and continues execution.",
            Self::Handler(_) => "Starts here each time the declared signal is received.",
            Self::Await(_) => {
                "Continues when the declared signal is next emitted on this instance."
            }
            Self::Expand(_) => "One use of a macro. Its body is expanded in place when compiled.",
            Self::Inputs(_) => "The values and execution paths that enter the macro.",
            Self::Outputs(_) => "The values and execution paths that leave the macro.",
        }
    }
}
