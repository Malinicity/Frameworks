//! What an assignment can compute from atoms.

use super::{Atom, Const, Qual, Ty};
use visual::graph::{Builtin, Operator, Relation, SymbolId};

/// How an `f64` becomes whole before it is an `i64`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rounding {
    Truncate,
    Floor,
    Ceiling,
    /// To the nearest; halves go away from zero.
    Nearest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arithmetic {
    Add,
    Subtract,
    Multiply,
    /// Toward zero for `i64`. A zero divisor is a fault.
    Divide,
    /// With the sign of the dividend. A zero divisor is a fault.
    Remainder,
    /// Of two f64 values only: neither faults.
    Minimum,
    Maximum,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rvalue {
    Const(Const),
    Use(Atom),
    /// Checked `i64` arithmetic; overflow is a fault.
    Int(Arithmetic, Atom, Atom),
    /// The sum or difference of a loop's own counters, whose range is already
    /// known: it cannot overflow and is not checked.
    Within(Arithmetic, Atom, Atom),
    /// `f64` arithmetic; a result that is not finite is a fault.
    Float(Arithmetic, Atom, Atom),
    ToFloat(Atom),
    /// `Divide` of the first by the second; the third is the result for a zero divisor.
    DivideOr(Atom, Atom, Atom),
    /// `f64` to `i64` after rounding; a value that does not fit is a fault.
    ToInt(Rounding, Atom),
    Not(Atom),
    /// A comparison of two numbers of one type.
    Compare(Relation, Atom, Atom),
    EnumEqual(Atom, Atom),
    /// Whether two values of one type are equal.
    Same(Atom, Atom),
    /// A value of the engine from its numbers, in their stored order.
    Compose(Builtin, Vec<Atom>),
    /// One number of a value of the engine, by its position.
    Component(Builtin, u8, Atom),
    /// An operator of a value of the engine. A part that does not fit is a fault.
    Operate(Operator, Builtin, Vec<Atom>),
    /// A structure from one atom per field, in declaration order.
    Make(Qual, Vec<Atom>),
    Field(Qual, SymbolId, Atom),
    With(Qual, SymbolId, Atom, Atom),
    /// A member of the object the atom refers to; a fault when it is null or gone.
    Member(Qual, Qual, Atom),
    /// The same object, as an instance of a related class. Whoever uses it as
    /// one checks that it is.
    Recast(Atom, Ty),
    /// Whether the object exists and is an instance of the class.
    Is(Qual, Atom),
    /// Whether it exists and is of the class and of no heir of it.
    Only(Qual, Atom),
    /// A cell that holds nothing, of the type it could hold.
    Empty(Ty),
    /// A cell that holds the value.
    Wrap(Atom),
    /// Whether a cell holds a value.
    Present(Atom),
    /// What a cell holds; a fault when it holds nothing, which no program the
    /// compiler writes does.
    ReadPresent(Atom),
    /// The item of a list at a place it is known to have.
    Item(Atom, Atom),
    /// How many turns a range from the first up to the second, without it,
    /// takes by steps of the third. A step of zero is a fault.
    Turns(Atom, Atom, Atom),
    /// What a gate of several outputs remembers after its next choice, from
    /// what it remembered, whether it begins again, whether it chooses at
    /// random, where it starts and the seed.
    Route(u8, [Atom; 5]),
    /// The items of the first list in the order of the keys of the second.
    Arrange(Atom, Atom),
    /// The function of the object, as the engine calls it.
    Callable(Atom, String),
    /// The output such a gate chose last, or none of them.
    Routed(Atom),
}
