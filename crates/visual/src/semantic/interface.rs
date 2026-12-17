//! What a document has taken of a class another document declares: the
//! members it builds nodes from and the classes that class inherits from, as
//! they were when the import was last updated.
//!
//! A taken member has an identity of its own in the importing document, so
//! its nodes are ordinary Get, Set, Call, Emit and Handler nodes, and they
//! resolve without the other document being open.

use super::{Access, Import, Port, Purity, Symbols, Visibility};
use crate::document::DocumentId;
use crate::graph::{Contract, DataType, Kind, Literal, Pin, PinSpec, SymbolId, ValueType};

/// A declaration of another document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Origin {
    pub document: DocumentId,
    pub symbol: SymbolId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TakenPort {
    /// The port in the document that declares the member.
    pub origin: SymbolId,
    pub port: Port,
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
}

impl Shape {
    pub fn ports(&self) -> impl Iterator<Item = &TakenPort> {
        let (first, second): (&[TakenPort], &[TakenPort]) = match self {
            Self::Variable { .. } => (&[], &[]),
            Self::Function {
                inputs, outputs, ..
            } => (inputs, outputs),
            Self::Signal { parameters } => (parameters, &[]),
        };
        first.iter().chain(second)
    }

    pub(crate) fn ports_mut(&mut self) -> impl Iterator<Item = &mut TakenPort> {
        let (first, second): (&mut [TakenPort], &mut [TakenPort]) = match self {
            Self::Variable { .. } => (&mut [], &mut []),
            Self::Function {
                inputs, outputs, ..
            } => (inputs, outputs),
            Self::Signal { parameters } => (parameters, &mut []),
        };
        first.iter_mut().chain(second)
    }

    /// Every typed value the shape states.
    pub(crate) fn defaults(&self) -> impl Iterator<Item = &Literal> {
        let own = match self {
            Self::Variable { default, .. } => Some(default),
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

fn title(verb: &str, import: &Import, member: &Taken) -> String {
    let mut title = String::from(verb);
    title.push_str(&import.name);
    title.push('.');
    title.push_str(&member.name);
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

    /// The nearest class that `id`, a class or an import, inherits from and
    /// that this document can name. For an import that is the nearest of its
    /// ancestors the document also imports.
    pub fn superclass(&self, id: SymbolId) -> Option<SymbolId> {
        if let Some(class) = self.class(id) {
            return class.base;
        }
        let lineage = &self.import(id)?.lineage;
        lineage.iter().find_map(|origin| {
            let mut imports = self.imports.iter();
            let same = |i: &&Import| i.document == origin.document && i.symbol == origin.symbol;
            Some(imports.find(same)?.id)
        })
    }

    /// The type of a variable or of a taken variable.
    pub fn variable_type(&self, id: SymbolId) -> Option<DataType> {
        if let Some(variable) = self.variable(id) {
            return Some(variable.ty());
        }
        match &self.taken(id)?.1.shape {
            Shape::Variable { default, .. } => Some(default.data_type()),
            Shape::Function { .. } | Shape::Signal { .. } => None,
        }
    }

    /// Whether a variable, declared here or taken, may be written.
    pub fn access(&self, id: SymbolId) -> Option<Access> {
        if let Some(variable) = self.variable(id) {
            return Some(variable.access);
        }
        match self.taken(id)?.1.shape {
            Shape::Variable { access, .. } => Some(access),
            Shape::Function { .. } | Shape::Signal { .. } => None,
        }
    }

    /// The contract of a node of `kind` that refers to a taken member.
    pub(super) fn taken_contract(&self, kind: Kind) -> Option<Contract> {
        let id = match kind {
            Kind::Get(id) | Kind::Set(id) | Kind::Call(id) => id,
            Kind::Emit(id) | Kind::Handler(id) => id,
            _ => return None,
        };
        let (import, member) = self.taken(id)?;
        let value = |ty: DataType| PinSpec::named(Pin::Value, ty.value(), &member.name);
        let next = || Vec::from([execution(Pin::Next)]);
        let (verb, inputs, outputs) = match (kind, &member.shape) {
            (Kind::Get(_), Shape::Variable { default, .. }) => {
                ("Get ", Vec::new(), Vec::from([value(default.data_type())]))
            }
            (Kind::Set(_), Shape::Variable { default, .. }) => {
                let inputs = Vec::from([execution(Pin::Enter), value(default.data_type())]);
                ("Set ", inputs, next())
            }
            (
                Kind::Call(_),
                Shape::Function {
                    inputs,
                    outputs,
                    purity,
                },
            ) => {
                let (enter, next) = purity.call_pins();
                ("Call ", pins(enter, inputs), pins(next, outputs))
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
        Some(Contract::resolved(
            &title(verb, import, member),
            inputs,
            outputs,
        ))
    }
}

impl Symbols {
    /// Whether `kind` refers to a taken member of the sort it needs.
    pub(super) fn takes(&self, kind: Kind) -> bool {
        self.taken_contract(kind).is_some()
    }
}

impl Purity {
    /// The execution pins a call of a function of this purity presents.
    pub(super) const fn call_pins(self) -> (Option<Pin>, Option<Pin>) {
        match self {
            Self::Impure => (Some(Pin::Enter), Some(Pin::Next)),
            Self::Pure => (None, None),
        }
    }
}

impl Symbols {
    /// The declared purity of a function, or of a taken function.
    pub(crate) fn purity(&self, id: SymbolId) -> Option<Purity> {
        if let Some(function) = self.function(id) {
            return Some(function.purity);
        }
        match self.taken(id)?.1.shape {
            Shape::Function { purity, .. } => Some(purity),
            Shape::Variable { .. } | Shape::Signal { .. } => None,
        }
    }
}
