//! The typed program the compiler reasons about between a graph and Rust.
//!
//! Each function is a control-flow graph of blocks in three-address form:
//! every statement reads atoms and writes at most a few locals, and every
//! value that crosses a statement has a local of its own, so that evaluation
//! order, faults and effects are explicit in the program and not left to the
//! shape of an expression. No block ever names a graph: a [`SiteId`] is all
//! that ties a statement to the node it came from.

use crate::origin::{SiteId, Sites};
use visual::graph::{Operation, Relation, SymbolId};

/// A declaration of one of the documents of the compilation.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Qual {
    pub document: u128,
    pub id: SymbolId,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct BlockId(pub u32);

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Text,
    Struct(Qual),
    Enum(Qual),
    Object(Qual),
    List(Box<Ty>),
    Set(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    /// A cell of the compiler's own that may hold a value; only a temporary
    /// ever has this type.
    Maybe(Box<Ty>),
}

impl Ty {
    /// Whether a value of this type is copied by the processor and never needs
    /// an explicit duplicate.
    pub fn is_plain(&self) -> bool {
        if let Self::Maybe(held) = self {
            return held.is_plain();
        }
        matches!(
            self,
            Self::Int | Self::Float | Self::Bool | Self::Enum(_) | Self::Object(_)
        )
    }
}

/// A value that needs no evaluation to read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Atom {
    Local(LocalId),
    Int(i64),
    Float(f32),
    Bool(bool),
}

/// A constant of any type, with every structure field spelled out.
#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i64),
    Float(f32),
    Bool(bool),
    Text(String),
    Case(Qual, SymbolId),
    Null(Qual),
    Record(Qual, Vec<Const>),
    List(Ty, Vec<Const>),
    Set(Ty, Vec<Const>),
    Map(Ty, Ty, Vec<(Const, Const)>),
}

/// How an `f32` becomes whole before it is an `i64`.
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
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rvalue {
    Const(Const),
    Use(Atom),
    /// Checked `i64` arithmetic; overflow is a fault.
    Int(Arithmetic, Atom, Atom),
    /// `f32` arithmetic; a result that is not finite is a fault.
    Float(Arithmetic, Atom, Atom),
    ToFloat(Atom),
    /// `Divide` of the first by the second; the third is the result for a zero divisor.
    DivideOr(Atom, Atom, Atom),
    /// `f32` to `i64` after rounding; a value that does not fit is a fault.
    ToInt(Rounding, Atom),
    Not(Atom),
    /// A comparison of two numbers of one type.
    Compare(Relation, Atom, Atom),
    EnumEqual(Atom, Atom),
    /// A structure from one atom per field, in declaration order.
    Make(Qual, Vec<Atom>),
    Field(Qual, SymbolId, Atom),
    With(Qual, SymbolId, Atom, Atom),
    /// A member of the object the atom refers to; a fault when it is null or gone.
    Member(Qual, SymbolId, Atom),
    /// A cell that holds nothing, of the type it could hold.
    Empty(Ty),
    /// A cell that holds the value.
    Wrap(Atom),
    /// Whether a cell holds a value.
    Present(Atom),
    /// What a cell holds; a fault when it holds nothing, which no program the
    /// compiler writes does.
    ReadPresent(Atom),
}

/// What a wait is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Awaited {
    /// Some seconds of the owner's time.
    Time(Atom),
    /// The next emission of a signal of the owner.
    Signal(SymbolId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Callee {
    Function(Qual),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Assign {
        dst: LocalId,
        value: Rvalue,
        site: SiteId,
    },
    /// A collection operation: its primary result and, for the operations
    /// that can miss, whether it found what it was asked for.
    Collect {
        dsts: [Option<LocalId>; 2],
        op: Operation,
        ty: Ty,
        args: Vec<Atom>,
        /// What a lookup that finds nothing hands out as its value.
        missing: Option<Const>,
        site: SiteId,
    },
    Call {
        dsts: Vec<Option<LocalId>>,
        callee: Callee,
        args: Vec<Atom>,
        site: SiteId,
    },
    Print {
        text: Atom,
        site: SiteId,
    },
    SetMember {
        class: Qual,
        field: SymbolId,
        receiver: Atom,
        value: Atom,
        site: SiteId,
    },
    Emit {
        class: Qual,
        signal: SymbolId,
        receiver: Atom,
        args: Vec<Atom>,
        site: SiteId,
    },
    /// Cancel every continuation the instance has waiting.
    CancelWaits {
        class: Qual,
        receiver: Atom,
        site: SiteId,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    Goto(BlockId),
    Branch {
        condition: Atom,
        then: BlockId,
        otherwise: BlockId,
    },
    /// One arm per case of the enumeration, in declaration order.
    Switch {
        value: Atom,
        arms: Vec<(Qual, SymbolId, BlockId)>,
    },
    Return(Vec<Atom>),
    /// Suspend the activation until `awaited`. What the
    /// activation still needs is moved into the owner and handed to the
    /// function that continues it, `part` of this handler.
    Wait {
        awaited: Awaited,
        part: u32,
        captured: Vec<LocalId>,
        site: SiteId,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub term: Term,
    pub site: SiteId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Param,
    /// A variable the author declared, owned by the function.
    Variable(Qual),
    Temp,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Local {
    pub ty: Ty,
    pub role: Role,
}

/// What a function is for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Variant {
    /// Declared by the author and called by name.
    Plain,
    /// The body that runs when `signal` reaches the instance. `index` counts
    /// the handlers of the declaring function.
    Handler { index: u32, signal: SymbolId },
    /// What a handler does after one of its waits.
    Resume {
        handler: u32,
        part: u32,
        signal: Option<SymbolId>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub variant: Variant,
    pub id: Qual,
    /// The class whose instance the first parameter is, for a method.
    pub owner: Option<Qual>,
    pub name: String,
    pub params: Vec<LocalId>,
    pub results: Vec<Ty>,
    pub locals: Vec<Local>,
    pub blocks: Vec<Block>,
    pub entry: BlockId,
    pub site: SiteId,
}

impl Function {
    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.blocks.get(usize::try_from(id.0).ok()?)
    }

    pub fn local(&self, id: LocalId) -> Option<&Local> {
        self.locals.get(usize::try_from(id.0).ok()?)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Field {
    pub id: SymbolId,
    pub name: String,
    pub ty: Ty,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Structure {
    pub id: Qual,
    pub name: String,
    pub fields: Vec<Field>,
    pub site: SiteId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Case {
    pub id: SymbolId,
    pub name: String,
    pub discriminant: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Enumeration {
    pub id: Qual,
    pub name: String,
    pub cases: Vec<Case>,
    pub site: SiteId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub id: SymbolId,
    pub name: String,
    pub ty: Ty,
    pub init: Const,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Signal {
    pub id: SymbolId,
    pub name: String,
    pub params: Vec<(String, Ty)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub id: Qual,
    pub name: String,
    pub members: Vec<Member>,
    pub signals: Vec<Signal>,
    pub site: SiteId,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// The documents of the closure, in the order they were lowered.
    pub documents: Vec<u128>,
    pub structures: Vec<Structure>,
    pub enumerations: Vec<Enumeration>,
    pub classes: Vec<Class>,
    pub functions: Vec<Function>,
    pub sites: Sites,
    /// Operations that fault whenever they are evaluated, on a side that may not run.
    pub warnings: Vec<SiteId>,
}

impl Program {
    pub fn class(&self, id: Qual) -> Option<&Class> {
        self.classes.iter().find(|item| item.id == id)
    }

    pub fn structure(&self, id: Qual) -> Option<&Structure> {
        self.structures.iter().find(|item| item.id == id)
    }

    pub fn enumeration(&self, id: Qual) -> Option<&Enumeration> {
        self.enumerations.iter().find(|item| item.id == id)
    }

    pub fn function(&self, id: Qual) -> Option<&Function> {
        let plain = |item: &&Function| item.variant == Variant::Plain;
        self.functions
            .iter()
            .filter(plain)
            .find(|item| item.id == id)
    }
}

impl Const {
    pub fn ty(&self) -> Ty {
        match self {
            Self::Int(_) => Ty::Int,
            Self::Float(_) => Ty::Float,
            Self::Bool(_) => Ty::Bool,
            Self::Text(_) => Ty::Text,
            Self::Case(of, _) => Ty::Enum(*of),
            Self::Null(class) => Ty::Object(*class),
            Self::Record(of, _) => Ty::Struct(*of),
            Self::List(of, _) => Ty::List(Box::new(of.clone())),
            Self::Set(of, _) => Ty::Set(Box::new(of.clone())),
            Self::Map(by, of, _) => Ty::Map(Box::new(by.clone()), Box::new(of.clone())),
        }
    }
}
