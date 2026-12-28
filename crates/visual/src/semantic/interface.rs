//! What a document has taken of a class another document declares: the
//! members it builds nodes from and the classes that class inherits from, as
//! they were when the import was last updated.
//!
//! A taken member has an identity of its own in the importing document, so
//! its nodes are ordinary Get, Set, Call, Emit and Handler nodes, and they
//! resolve without the other document being open.

use super::{
    Access, Import, Native, NativeMember, Passing, Port, Purity, Receiver, Symbols, Visibility,
};
use crate::document::DocumentId;
use crate::graph::{Contract, DataType, Kind, Literal, Pin, PinSpec, SymbolId, ValueType};

/// A declaration of another document.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Origin {
    pub document: DocumentId,
    pub symbol: SymbolId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TakenPort {
    /// The port in the document that declares the member.
    pub origin: SymbolId,
    pub port: Port,
    /// How the engine spells the value. A port of a document is natural.
    pub passing: Passing,
    /// Whether the engine has a value of its own for it, used while nothing
    /// is connected.
    pub optional: bool,
}

impl TakenPort {
    /// A port of a document.
    pub const fn plain(origin: SymbolId, port: Port) -> Self {
        Self {
            origin,
            port,
            passing: Passing::Natural,
            optional: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Shape {
    Variable {
        /// States the type. Nominal types in it are imports of this document.
        default: Literal,
        access: Access,
    },
    Function {
        purity: Purity,
        inputs: Vec<TakenPort>,
        outputs: Vec<TakenPort>,
    },
    Signal {
        parameters: Vec<TakenPort>,
    },
    /// A value that never changes.
    Constant(Literal),
}

impl Shape {
    /// Whether both are the same sort of member.
    pub(crate) const fn is_like(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::Function { .. }, Self::Function { .. })
                | (Self::Variable { .. }, Self::Variable { .. })
                | (Self::Signal { .. }, Self::Signal { .. })
                | (Self::Constant(_), Self::Constant(_))
        )
    }

    pub fn ports(&self) -> impl Iterator<Item = &TakenPort> {
        let (first, second): (&[TakenPort], &[TakenPort]) = match self {
            Self::Variable { .. } | Self::Constant(_) => (&[], &[]),
            Self::Function {
                inputs, outputs, ..
            } => (inputs, outputs),
            Self::Signal { parameters } => (parameters, &[]),
        };
        first.iter().chain(second)
    }

    pub(crate) fn ports_mut(&mut self) -> impl Iterator<Item = &mut TakenPort> {
        let (first, second): (&mut [TakenPort], &mut [TakenPort]) = match self {
            Self::Variable { .. } | Self::Constant(_) => (&mut [], &mut []),
            Self::Function {
                inputs, outputs, ..
            } => (inputs, outputs),
            Self::Signal { parameters } => (parameters, &mut []),
        };
        first.iter_mut().chain(second)
    }

    /// The type a read of it gives.
    pub fn value(&self) -> Option<&Literal> {
        match self {
            Self::Variable { default, .. } | Self::Constant(default) => Some(default),
            Self::Function { .. } | Self::Signal { .. } => None,
        }
    }

    /// The type of the one value a call of it gives.
    pub fn answer(&self) -> Option<DataType> {
        match self {
            Self::Function { outputs, .. } => outputs.first().map(|held| held.port.ty()),
            _ => None,
        }
    }

    /// Whether a variable of this shape may be written.
    const fn access(&self) -> Option<Access> {
        match self {
            Self::Variable { access, .. } => Some(*access),
            Self::Constant(_) => Some(Access::ReadOnly),
            Self::Function { .. } | Self::Signal { .. } => None,
        }
    }

    const fn purity(&self) -> Option<Purity> {
        match self {
            Self::Function { purity, .. } => Some(*purity),
            _ => None,
        }
    }

    /// Every typed value the shape states.
    pub(crate) fn defaults(&self) -> impl Iterator<Item = &Literal> {
        let own = match self {
            Self::Variable { default, .. } | Self::Constant(default) => Some(default),
            Self::Function { .. } | Self::Signal { .. } => None,
        };
        own.into_iter()
            .chain(self.ports().map(|taken| &taken.port.default))
    }
}

/// A member of an imported class.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Taken {
    /// Its identity in the importing document: what nodes refer to.
    pub id: SymbolId,
    pub origin: Origin,
    pub name: Box<str>,
    pub visibility: Visibility,
    /// Whether it is a function that needs no instance of its class.
    pub receiver: Receiver,
    /// Whether the games of others can ask for it.
    pub remote: bool,
    pub shape: Shape,
}

fn execution(pin: Pin) -> PinSpec {
    PinSpec::named(pin, ValueType::Execution, pin.label())
}

fn pins(lead: Option<Pin>, ports: &[TakenPort]) -> Vec<PinSpec> {
    let ports = ports.iter().map(|taken| {
        let port = &taken.port;
        PinSpec::named(Pin::Port(port.id), port.ty().value(), &port.name)
    });
    lead.map(execution).into_iter().chain(ports).collect()
}

fn title(verb: &str, [owner, member]: [&str; 2]) -> String {
    let mut title = String::from(verb);
    title.push_str(owner);
    title.push('.');
    title.push_str(member);
    title
}

impl Symbols {
    /// The taken member `id`, with the import it was taken through.
    pub fn taken(&self, id: SymbolId) -> Option<(&Import, &Taken)> {
        self.imports.iter().find_map(|import| {
            let mut members = import.members.iter();
            Some((import, members.find(|member| member.id == id)?))
        })
    }

    /// The shape of the member `id` taken of another document or of the
    /// engine, with the names of its owner and its own.
    pub fn shape(&self, id: SymbolId) -> Option<([&str; 2], &Shape)> {
        if let Some((import, member)) = self.taken(id) {
            return Some(([&import.name, &member.name], &member.shape));
        }
        let named: (&Native, &NativeMember) = self.native_member(id)?;
        Some(([&named.0.name, &named.1.name], &named.1.shape))
    }

    /// The nearest class that `id`, a class or an import, inherits from and
    /// that this document can name. For an import that is the nearest of its
    /// ancestors the document also imports.
    pub fn superclass(&self, id: SymbolId) -> Option<SymbolId> {
        if let Some(class) = self.class(id) {
            let root = || self.root().filter(|_| !class.ability);
            return class.base.or_else(root);
        }
        if let Some(native) = self.native(id) {
            return self.nearest(native.lineage.iter().map(|name| &**name));
        }
        let import = self.import(id)?;
        let declared = import.lineage.iter().find_map(|origin| {
            let mut imports = self.imports.iter();
            let same = |i: &&Import| i.origin() == Some(*origin);
            Some(imports.find(same)?.id)
        });
        declared.or_else(|| {
            if import.roots.is_empty() {
                self.root()
            } else {
                self.nearest(import.roots.iter().map(|name| &**name))
            }
        })
    }

    /// The type of a variable or of a taken variable.
    pub fn variable_type(&self, id: SymbolId) -> Option<DataType> {
        if let Some(variable) = self.variable(id) {
            return Some(variable.ty());
        }
        Some(self.shape(id)?.1.value()?.data_type())
    }

    /// Whether a variable, declared here or taken, may be written.
    pub fn access(&self, id: SymbolId) -> Option<Access> {
        if let Some(variable) = self.variable(id) {
            return Some(variable.access);
        }
        self.shape(id)?.1.access()
    }

    /// The contract of a node of `kind` that refers to a taken member.
    pub(super) fn taken_contract(&self, kind: Kind) -> Option<Contract> {
        let id = match kind {
            Kind::Get(id) | Kind::Set(id) | Kind::Call(id) | Kind::Parent(id) => id,
            Kind::Emit(id) | Kind::Handler(id) => id,
            _ => return None,
        };
        let (names, shape) = self.shape(id)?;
        let value = |ty: DataType| PinSpec::named(Pin::Value, ty.value(), names[1]);
        let next = || Vec::from([execution(Pin::Next)]);
        let (verb, inputs, outputs) = match (kind, shape) {
            (Kind::Get(_), Shape::Variable { default, .. } | Shape::Constant(default)) => {
                ("Get ", Vec::new(), Vec::from([value(default.data_type())]))
            }
            (Kind::Set(_), Shape::Variable { default, .. }) => {
                let inputs = Vec::from([execution(Pin::Enter), value(default.data_type())]);
                ("Set ", inputs, next())
            }
            (
                Kind::Call(_) | Kind::Parent(_),
                Shape::Function {
                    inputs,
                    outputs,
                    purity,
                },
            ) => {
                let (enter, next) = purity.call_pins();
                let verb = if matches!(kind, Kind::Parent(_)) {
                    // The engine runs its own part of a method by itself.
                    self.taken(id)?;
                    "Parent: "
                } else if self.is_dynamic(id) {
                    "Dynamic: "
                } else {
                    "Call "
                };
                (verb, pins(enter, inputs), pins(next, outputs))
            }
            (Kind::Emit(_), Shape::Signal { parameters }) => {
                ("Emit ", pins(Some(Pin::Enter), parameters), next())
            }
            (Kind::Handler(_), Shape::Signal { parameters }) => {
                ("On ", Vec::new(), pins(Some(Pin::Next), parameters))
            }
            _ => return None,
        };
        let inputs = super::resolve::addressed(inputs, self.target_pin(kind));
        Some(Contract::resolved(&title(verb, names), inputs, outputs))
    }
}

impl Symbols {
    /// Whether `kind` refers to a taken member of the sort it needs.
    pub(super) fn takes(&self, kind: Kind) -> bool {
        self.taken_contract(kind).is_some()
    }
}

impl Purity {
    /// What a call of a function of this purity is told as.
    pub(super) const fn verb(self) -> &'static str {
        match self {
            Self::Impure | Self::Pure => "Call ",
            Self::Waits => "Wait for ",
        }
    }

    /// The execution pins a call of a function of this purity presents.
    pub(super) const fn call_pins(self) -> (Option<Pin>, Option<Pin>) {
        match self {
            Self::Impure | Self::Waits => (Some(Pin::Enter), Some(Pin::Next)),
            Self::Pure => (None, None),
        }
    }
}

impl Symbols {
    /// Whether `id` is a function of this document that may suspend.
    pub fn waits(&self, id: SymbolId) -> bool {
        let held = self.function(id);
        held.is_some_and(|held| held.purity == Purity::Waits)
    }

    /// The declared purity of a function, or of a taken function.
    pub fn purity(&self, id: SymbolId) -> Option<Purity> {
        if let Some(function) = self.function(id) {
            return Some(function.purity);
        }
        self.shape(id)?.1.purity()
    }
}
