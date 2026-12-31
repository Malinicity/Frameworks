//! The typed program the compiler reasons about between a graph and Rust.
//!
//! Each function is a control-flow graph of blocks in three-address form:
//! every statement reads atoms and writes at most a few locals, and every
//! value that crosses a statement has a local of its own, so that evaluation
//! order, faults and effects are explicit in the program and not left to the
//! shape of an expression. No block ever names a graph: a [`SiteId`] is all
//! that ties a statement to the node it came from.

mod constant;
mod contents;
mod program;
mod rvalue;

pub use constant::Const;
pub use contents::{
    Animation, Curved, Declared, Fed, Machine, Moment, Root, Table, Timeline, Told, Widget,
    WidgetCall,
};
pub use rvalue::{Arithmetic, Rounding, Rvalue};

pub use program::{
    Case, Class, Enumeration, Field, Library, Member, Program, RuleNames, Saved, Shown, Signal,
    SignalId, Structure,
};

use crate::aid::Aid;
use crate::native::Native;
use crate::origin::SiteId;
use visual::graph::{AbilityEvent, AbilityNode, Builtin, Operation, SymbolId};
use visual::semantic::{Holding, Remote};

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
    /// A reference to an instance of a class, kept as the class asks for.
    Object(Qual, Holding),
    /// A reference that never keeps its object alive.
    Weak(Qual),
    /// Where a resource is stored, without loading it.
    Stored(Qual),
    Builtin(Builtin),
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
        match self {
            Self::Int | Self::Float | Self::Bool | Self::Enum(_) | Self::Weak(_) => true,
            Self::Object(_, holding) => *holding == Holding::Identity,
            Self::Builtin(of) => !matches!(
                of,
                Builtin::StringName | Builtin::NodePath | Builtin::Callable
            ),
            _ => false,
        }
    }
}

/// A value that needs no evaluation to read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Atom {
    Local(LocalId),
    Int(i64),
    Float(f64),
    Bool(bool),
    /// Whether this is a Debug build, known when the crate is compiled.
    Development,
}

/// What a wait is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Awaited {
    /// Some seconds of the owner's time.
    Time(Atom),
    /// The same, forgetting whoever waits at the same node already.
    Restart(Atom),
    /// The next emission of a signal of an object, for no longer than some
    /// seconds of the owner's time when they are above zero.
    Signal {
        signal: SignalId,
        source: Atom,
        limit: Atom,
    },
    /// The end of a job of the engine, which the wait starts.
    End { what: Aid, args: Vec<Atom> },
    /// Something an ability waits for in the world of the core.
    Ability { node: AbilityNode, args: Vec<Atom> },
}

/// What wakes a part of a handler besides its time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Woken {
    Time,
    Signal(SignalId),
    End,
    Ability(AbilityNode),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Callee {
    /// A declared function, as the class runs it when it belongs to one.
    Function(Qual, Option<Qual>),
    /// A member of an object whose class is known only when it runs.
    Any(Qual, Reach),
}

/// What is done with a member of an object of several possible classes.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Reach {
    Call,
    Read,
    Write,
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
        field: Qual,
        receiver: Atom,
        value: Atom,
        site: SiteId,
    },
    Emit {
        signal: SignalId,
        receiver: Atom,
        args: Vec<Atom>,
        site: SiteId,
    },
    /// A use of a member of the engine. An argument that is absent is left
    /// to the engine.
    Native {
        dst: Option<LocalId>,
        what: Box<Native>,
        receiver: Option<Atom>,
        args: Vec<Option<Atom>>,
        site: SiteId,
    },
    /// Undo every connection a signal of an object has to a function.
    Unbind {
        signal: SignalId,
        source: Atom,
        site: SiteId,
    },
    /// Join a signal of an object to a method of another, undo it or ask.
    Listen {
        dst: Option<LocalId>,
        tie: visual::graph::Tie,
        signal: SignalId,
        /// What the engine calls the method.
        method: String,
        source: Atom,
        receiver: Atom,
        site: SiteId,
    },
    /// A use of the support code: what it gives, what it is told the class
    /// of what it finds is, and what it takes.
    Serve {
        dsts: Vec<Option<LocalId>>,
        what: Aid,
        class: Option<Qual>,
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

impl Stmt {
    pub const fn site(&self) -> SiteId {
        match self {
            Self::Assign { site, .. }
            | Self::Collect { site, .. }
            | Self::Call { site, .. }
            | Self::Print { site, .. }
            | Self::SetMember { site, .. }
            | Self::Emit { site, .. }
            | Self::Native { site, .. }
            | Self::Unbind { site, .. }
            | Self::Listen { site, .. }
            | Self::Serve { site, .. }
            | Self::CancelWaits { site, .. } => *site,
        }
    }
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
    /// Fault with what the author wrote.
    Fail {
        message: Atom,
        site: SiteId,
    },
    /// Suspend the activation until `awaited`. What the
    /// activation still needs is moved into the owner and handed to the
    /// function that continues it, `part` of this handler.
    Wait {
        awaited: Awaited,
        part: u32,
        captured: Vec<LocalId>,
        /// What the wait itself gives to that part, after what it captured:
        /// whether the signal arrived, whether the time ran out instead, and
        /// what the signal carried.
        carries: Vec<LocalId>,
        /// Where this activation goes on once the wait is armed; `None` when
        /// it ends there. Only the output of a Sequence of an ability has one.
        then: Option<BlockId>,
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
    Handler { index: u32, signal: SignalId },
    /// What an ability does at an event of the core, counted with the handlers.
    Event { index: u32, event: AbilityEvent },
    /// What runs at a moment of a timeline, counted with the handlers.
    Moment {
        index: u32,
        timeline: Qual,
        moment: Moment,
    },
    /// What a handler does after one of its waits.
    Resume { handler: u32, part: u32, by: Woken },
    /// Finds which class the object is of and goes to its member.
    Any(Reach),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub variant: Variant,
    pub id: Qual,
    /// The class whose instance the first parameter is, for a method.
    pub owner: Option<Qual>,
    /// The class that declares it, which `owner` is or inherits from.
    pub from: Option<Qual>,
    /// Whether `owner` has another in its place, so that only a call that
    /// names it enters it.
    pub replaced: bool,
    /// How others may ask for it, and what lets them.
    pub remote: Option<(Remote, Option<Qual>)>,
    /// The method of the engine it implements: the engine calls it.
    pub hook: Option<Box<Native>>,
    pub name: String,
    pub params: Vec<LocalId>,
    pub results: Vec<Ty>,
    pub locals: Vec<Local>,
    pub blocks: Vec<Block>,
    /// Which locals hold what a pin or a variable of the graph has.
    pub(crate) shown: Vec<crate::readable::Shown>,
    pub entry: BlockId,
    pub site: SiteId,
}

impl Function {
    /// Whether it is declared in `class` and needs no instance of it.
    pub fn is_static_of(&self, class: Qual) -> bool {
        self.owner.is_none() && self.from == Some(class)
    }

    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.blocks.get(usize::try_from(id.0).ok()?)
    }

    pub fn local(&self, id: LocalId) -> Option<&Local> {
        self.locals.get(usize::try_from(id.0).ok()?)
    }
}
