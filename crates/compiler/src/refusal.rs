//! Why a document was not compiled.
//!
//! A refusal is a result, never a panic and never a partial emission: when one
//! is returned nothing was generated. Authoring findings of error severity are
//! carried as they are; everything the compiler itself decides has an `FC`
//! identifier of its own.

use crate::origin::Origin;
use visual::authoring::Code;

/// A node family that exists for authoring and has no executable meaning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unsupported {
    /// The sample character nodes name an engine contract that does not exist
    /// yet, so nothing says what they do.
    SampleGameplay,
    /// A comparison whose operator the node does not state.
    UnstatedComparison,
    /// A typed constant without a stored value.
    ValuelessConstant,
    /// An untyped placeholder that stands where a call or macro will be.
    Placeholder,
    /// A wait outside an event graph, or one the compiler cannot place.
    Wait,
    /// A class that inherits, or a function that overrides.
    Inheritance,
    /// A variable of the document itself, which has no instance to live in.
    DocumentState,
    /// A signal of the document itself, which has no instance to emit it.
    DocumentSignal,
    /// A signal parameter that has no form the engine can carry.
    SignalParameter,
    /// Nodes in a graph that is not the body of a function or macro.
    FreeGraph,
    /// A name the engine would see twice, or that is not a name it can see.
    EngineName,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    /// A finding of the authoring analysis that no compilation may ignore.
    Finding(Code),
    /// A class is imported from a document the closure does not hold.
    MissingDocument,
    /// A declaration was taken from a document whose source has since changed.
    StaleInterface,
    Unsupported(Unsupported),
    /// The control flow has a loop that can be entered at more than one node.
    /// An operation on constants that has no value, evaluated every time
    /// execution reaches the node that needs it.
    AlwaysFaults,
    Irreducible,
    /// The program is larger than the compiler admits.
    TooLarge,
    /// The compiler's own invariants failed. This is a defect of the
    /// compiler, never of the document.
    Internal(&'static str),
}

impl Reason {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Finding(_) => "FW",
            Self::MissingDocument => "FC0001",
            Self::StaleInterface => "FC0002",
            Self::Unsupported(Unsupported::SampleGameplay) => "FC0003",
            Self::Unsupported(Unsupported::UnstatedComparison) => "FC0004",
            Self::Unsupported(Unsupported::ValuelessConstant) => "FC0005",
            Self::Unsupported(Unsupported::Placeholder) => "FC0006",
            Self::Unsupported(Unsupported::Wait) => "FC0007",
            Self::Unsupported(Unsupported::Inheritance) => "FC0010",
            Self::Unsupported(Unsupported::DocumentState) => "FC0011",
            Self::Unsupported(Unsupported::DocumentSignal) => "FC0012",
            Self::Unsupported(Unsupported::SignalParameter) => "FC0013",
            Self::Unsupported(Unsupported::FreeGraph) => "FC0014",
            Self::Unsupported(Unsupported::EngineName) => "FC0015",
            Self::Irreducible => "FC0008",
            Self::AlwaysFaults => "FC0016",
            Self::TooLarge => "FC0009",
            Self::Internal(_) => "FC0099",
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::Finding(code) => code.message(),
            Self::MissingDocument => {
                "A class is imported from a document that was not supplied to the compiler."
            }
            Self::StaleInterface => {
                "A taken interface no longer matches its source. Update the import first."
            }
            Self::Unsupported(Unsupported::SampleGameplay) => {
                "This sample character node has no executable contract. Use declared variables, functions and signals."
            }
            Self::Unsupported(Unsupported::UnstatedComparison) => {
                "This comparison does not state which operator it applies, so it cannot be compiled."
            }
            Self::Unsupported(Unsupported::ValuelessConstant) => {
                "This constant stores no value. Use a typed literal."
            }
            Self::Unsupported(Unsupported::Placeholder) => {
                "A placeholder cannot be compiled. Replace it with a declared function or macro."
            }
            Self::Unsupported(Unsupported::Wait) => "This wait cannot be placed in compiled code.",
            Self::Unsupported(Unsupported::Inheritance) => {
                "Inheritance between compiled classes is not compiled yet. Use a class without a base or overrides."
            }
            Self::Unsupported(Unsupported::DocumentState) => {
                "A variable of the document has no instance to live in. Declare it in a class."
            }
            Self::Unsupported(Unsupported::DocumentSignal) => {
                "A signal of the document has no instance to emit it. Declare it in a class."
            }
            Self::Unsupported(Unsupported::SignalParameter) => {
                "A signal parameter must be an integer, float, boolean, text or enumeration."
            }
            Self::Unsupported(Unsupported::FreeGraph) => {
                "Nodes that are not part of a function or macro never run. Move them into a function."
            }
            Self::Unsupported(Unsupported::EngineName) => {
                "The engine sees this name twice, or it is not made of ASCII letters, digits and _. Rename it."
            }
            Self::AlwaysFaults => {
                "This operation has no value for its constant operands: it always faults, so the nodes after it could never run."
            }
            Self::Irreducible => {
                "A loop here can be entered at more than one node, and structured code cannot express that."
            }
            Self::TooLarge => "The program exceeds a limit of the compiler.",
            Self::Internal(_) => {
                "The compiler failed an internal check. This is a compiler defect."
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refusal {
    pub reason: Reason,
    /// The node or declaration the refusal is about, when there is one.
    pub origin: Option<Origin>,
}

impl Refusal {
    pub const fn new(reason: Reason) -> Self {
        Self {
            reason,
            origin: None,
        }
    }

    pub fn at(reason: Reason, origin: Origin) -> Self {
        Self {
            reason,
            origin: Some(origin),
        }
    }

    /// The same, at `origin` when it does not already say where.
    pub(crate) fn found_at(mut self, origin: Option<&Origin>) -> Self {
        if self.origin.is_none() {
            self.origin = origin.cloned();
        }
        self
    }

    pub const fn internal(what: &'static str) -> Self {
        Self::new(Reason::Internal(what))
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let id = match self.reason {
            Reason::Finding(code) => code.id(),
            other => other.id(),
        };
        formatter.write_str(id)?;
        formatter.write_str(": ")?;
        formatter.write_str(self.reason.message())?;
        if let Reason::Internal(what) = self.reason {
            formatter.write_str(" (")?;
            formatter.write_str(what)?;
            formatter.write_str(")")?;
        }
        Ok(())
    }
}

impl std::error::Error for Refusal {}

/// Something the compiler accepts and the author should look at.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Warning {
    pub id: &'static str,
    pub message: &'static str,
    pub origin: Origin,
}

impl Warning {
    /// An operation on constants that faults whenever a side that is not
    /// certain to run does evaluate it.
    pub(crate) fn may_always_fault(origin: Origin) -> Self {
        Self {
            id: "FW0001",
            message: "This operation always faults when it is evaluated: its operands are constants. It runs only if the choice that guards it takes that side.",
            origin,
        }
    }
}
