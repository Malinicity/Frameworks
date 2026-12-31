//! Why a document was not compiled.
//!
//! A refusal is a result, never a panic and never a partial emission: when one
//! is returned nothing was generated. Authoring findings of error severity are
//! carried as they are; everything the compiler itself decides has an `FC`
//! identifier of its own.

use crate::limits::Bound;
use crate::origin::Origin;
use visual::authoring::Code;

mod gathered;
mod warning;
pub(crate) use gathered::Gathered;
pub use warning::Warning;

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
    /// A wait of an ability in a Sequence output of a function that waits,
    /// with outputs after it.
    TurnInFunction,
    /// A class that inherits from itself across documents.
    Inheritance,
    /// A variable of the document itself, which has no instance to live in.
    DocumentState,
    /// A signal of the document itself, which has no instance to emit it.
    DocumentSignal,
    /// A signal parameter that has no form the engine can carry.
    SignalParameter,
    /// A function still marked as one that scripts may replace.
    ScriptDispatch,
    /// A class that is written in a script of the project: only native classes are compiled.
    Script,
    /// Nodes in a graph that is not the body of a function or macro.
    FreeGraph,
    /// A member of the engine used in a way it has no form for.
    NativeUse,
    /// A name the engine would see twice, or that is not a name it can see.
    EngineName,
    /// A name the engine already has for a class of its own.
    EngineClass,
    /// A node that begins again while it is still running.
    Reentry,
    /// A wire that leaves or continues a loop from outside of it.
    OutsideLoop,
    /// A class that makes itself with more than it owns.
    Construction,
    /// A structure in a file, with something a file cannot hold.
    Saved,
    /// A node that remembers something, where no instance can keep it.
    NoInstance,
    /// What only the Godot editor has, in code of the game.
    EditorOnly,
    /// A change an editor tool makes that could not be undone.
    NotUndone,
    /// An editor tool that needs a document with classes of the game.
    GameClasses,
    /// A node that is turned off and cannot be passed over.
    TurnedOff,
    /// A timeline of a class that is not a node.
    TimelineOutsideNode,
    /// A function only the engine could reach, with more inputs than it carries.
    EngineInputs,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    /// A finding of the authoring analysis that no compilation may ignore.
    Finding(Code),
    /// A class is imported from a document the closure does not hold.
    MissingDocument,
    /// A document of the project imports one that is left out of it.
    ExcludedDocument,
    /// Two documents of the project have the same identity.
    RepeatedDocument,
    /// A declaration was taken from a document whose source has since changed.
    StaleInterface,
    /// A member of the engine is not as it was when the document took it.
    NativeChanged,
    /// The engine in use does not have a member the document took.
    NativeGone,
    Unsupported(Unsupported),
    /// An operation on constants that has no value, evaluated every time
    /// execution reaches the node that needs it.
    AlwaysFaults,
    /// The control flow has a loop that can be entered at more than one node.
    Irreducible,
    /// The program is larger than the compiler admits.
    TooLarge(Bound),
    /// The tables of the rules of the game cannot become its content: what is wrong with them.
    GameContent(&'static str),
    /// The same, of one row of a table, or of one field of its structure, counted from one.
    TableContent {
        why: &'static str,
        field: bool,
        at: u32,
    },
    /// The same, of one beat of a dialogue, counted as the dialogue counts them.
    BeatContent {
        why: &'static str,
        beat: u32,
    },
    /// The same, of one state of a state tree, the root being state zero.
    StateContent {
        why: &'static str,
        state: u32,
    },
    /// What is wrong with one control of a widget, by its identity in the widget.
    Widget {
        why: &'static str,
        node: u32,
    },
    /// What is wrong with a state machine of animations, and the identity in
    /// it of the state or parameter concerned; zero for the machine whole.
    Animation {
        why: &'static str,
        part: u32,
    },
    /// What a graph of an ability, or a use of one, cannot do.
    Ability(&'static str),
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
            Self::Unsupported(Unsupported::TurnInFunction) => "FC0040",
            Self::Unsupported(Unsupported::Inheritance) => "FC0010",
            Self::Unsupported(Unsupported::DocumentState) => "FC0011",
            Self::Unsupported(Unsupported::DocumentSignal) => "FC0012",
            Self::Unsupported(Unsupported::SignalParameter) => "FC0013",
            Self::Unsupported(Unsupported::ScriptDispatch) => "FC0024",
            Self::Unsupported(Unsupported::FreeGraph) => "FC0014",
            Self::Unsupported(Unsupported::EngineName) => "FC0015",
            Self::Unsupported(Unsupported::NativeUse) => "FC0017",
            Self::Unsupported(Unsupported::EngineClass) => "FC0018",
            Self::Unsupported(Unsupported::Reentry) => "FC0021",
            Self::Unsupported(Unsupported::OutsideLoop) => "FC0022",
            Self::Unsupported(Unsupported::NoInstance) => "FC0023",
            Self::Unsupported(Unsupported::Construction) => "FC0025",
            Self::Unsupported(Unsupported::Saved) => "FC0026",
            Self::Unsupported(Unsupported::EditorOnly) => "FC0027",
            Self::Unsupported(Unsupported::NotUndone) => "FC0028",
            Self::Unsupported(Unsupported::GameClasses) => "FC0029",
            Self::Unsupported(Unsupported::TurnedOff) => "FC0032",
            Self::Unsupported(Unsupported::Script) => "FC0034",
            Self::NativeChanged => "FC0030",
            Self::NativeGone => "FC0031",
            Self::ExcludedDocument => "FC0019",
            Self::RepeatedDocument => "FC0020",
            Self::Irreducible => "FC0008",
            Self::AlwaysFaults => "FC0016",
            Self::TooLarge(_) => "FC0009",
            Self::GameContent(_)
            | Self::TableContent { .. }
            | Self::BeatContent { .. }
            | Self::StateContent { .. } => "FC0033",
            Self::Widget { .. } => "FC0035",
            Self::Animation { .. } => "FC0036",
            Self::Unsupported(Unsupported::TimelineOutsideNode) => "FC0037",
            Self::Ability(_) => "FC0038",
            Self::Unsupported(Unsupported::EngineInputs) => "FC0039",
            Self::Internal(_) => "FC0099",
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::Finding(code) => code.message(),
            Self::MissingDocument => {
                "A class is imported from a document that was not supplied to the compiler."
            }
            Self::ExcludedDocument => {
                "This document imports one that is excluded from the project. Include it, or remove the import."
            }
            Self::RepeatedDocument => {
                "Two files of the project are the same document. Remove one, or save it as a new document."
            }
            Self::Unsupported(Unsupported::EngineClass) => {
                "The engine has a class with this name. Rename it."
            }
            Self::StaleInterface => {
                "A taken interface no longer matches its source. Update the import first."
            }
            Self::NativeChanged => {
                "The engine or the project now states this otherwise than when the document took it. Use Tools · Sync Project Catalog, then Tools · Update Engine Members, and look at its pins."
            }
            Self::NativeGone => {
                "The engine or the project no longer has this as it is used. Use another, or build with what it was taken from."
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
            Self::Unsupported(Unsupported::TurnInFunction) => {
                "This wait would hold back the next Sequence output of a function that waits. Put the Sequence in the event graph, or the wait in its last output."
            }
            Self::Unsupported(Unsupported::Inheritance) => {
                "This class inherits from itself through other documents. Change the base of one of them."
            }
            Self::Unsupported(Unsupported::DocumentState) => {
                "A variable of the document has no instance to live in. Move it to a class, or make it a constant by reading it only."
            }
            Self::Unsupported(Unsupported::DocumentSignal) => {
                "A signal of the document has no instance to emit it. Move it to a class."
            }
            Self::Unsupported(Unsupported::SignalParameter) => {
                "The engine cannot carry a structure in a signal. Give the signal the fields as parameters of their own."
            }
            Self::Unsupported(Unsupported::ScriptDispatch) => {
                "Scripts no longer replace functions. Turn off \"Overridable by scripts\" on this one."
            }
            Self::Unsupported(Unsupported::FreeGraph) => {
                "Nodes that are not part of a function or macro never run. Move them into a function."
            }
            Self::Unsupported(Unsupported::EngineName) => {
                "The engine already has this name, would see it twice, or it is not made of ASCII letters, digits and _. Rename it; to change what an engine member does, use its Override action."
            }
            Self::Unsupported(Unsupported::NativeUse) => {
                "The engine has no way to use this member like this. Update the native members of the document."
            }
            Self::Unsupported(Unsupported::Saved) => {
                "Save and Load take a structure whose fields, and those of the structures inside it, all have a value to start with and hold no objects and no functions."
            }
            Self::Unsupported(Unsupported::Construction) => {
                "Construction takes and gives nothing, and only works on the node and on what it creates: no files, network, waits, time, signals, other scenes or calls by name."
            }
            Self::Unsupported(Unsupported::EditorOnly) => {
                "The game reaches something that only the Godot editor has. Take it out of this path, or mark the document as an editor tool."
            }
            Self::Unsupported(Unsupported::NotUndone) => {
                "An editor tool cannot do this: it would change a node, a resource or a file at once, and nothing could undo it. A tool plans property changes and adding, removing, renaming and reparenting nodes."
            }
            Self::Unsupported(Unsupported::GameClasses) => {
                "An editor tool cannot import a document with classes: the library of the game already has them in the editor. Move what it needs to a document of functions and types."
            }
            Self::Unsupported(Unsupported::Script) => {
                "This uses a class written in a script, or one of the engine that loads or runs scripts. Frameworks compiles native Rust only: replace it with a native class."
            }
            Self::Unsupported(Unsupported::TurnedOff) => {
                "This node is turned off, or runs in a Debug build only, and cannot be passed over: execution does not go through it by one way only, it waits, or its values are used. Turn it on for every build, or remove it."
            }
            Self::Unsupported(Unsupported::TimelineOutsideNode) => {
                "A timeline needs a class that is a node: only a node sees time pass."
            }
            Self::Unsupported(Unsupported::EngineInputs) => {
                "A function that other games ask for, or that a Callable names, takes at most 14 values: the engine carries no more. Give it fewer inputs."
            }
            Self::Unsupported(Unsupported::Reentry) => Code::Reentry.message(),
            Self::Unsupported(Unsupported::OutsideLoop) => Code::OutsideLoop.message(),
            Self::Unsupported(Unsupported::NoInstance) => Code::NoInstance.message(),
            Self::AlwaysFaults => {
                "This operation has no value for its constant operands: it always faults, so the nodes after it could never run."
            }
            Self::Irreducible => {
                "A loop here can be entered at more than one node, and structured code cannot express that."
            }
            Self::TooLarge(bound) => bound.message(),
            Self::GameContent(_)
            | Self::TableContent { .. }
            | Self::BeatContent { .. }
            | Self::StateContent { .. } => {
                "The tables of the rules of the game cannot become its content."
            }
            Self::Widget { .. } => "A widget cannot be built as it is.",
            Self::Animation { .. } => "An animation state machine cannot be built as it is.",
            Self::Ability(_) => "An ability graph cannot be built as it is.",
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
    /// The other places: one that does not go with it, or those it is reached
    /// from, the nearest first.
    pub others: Vec<Origin>,
}

impl Refusal {
    pub const fn new(reason: Reason) -> Self {
        Self {
            reason,
            origin: None,
            others: Vec::new(),
        }
    }

    pub fn at(reason: Reason, origin: Origin) -> Self {
        Self {
            reason,
            origin: Some(origin),
            others: Vec::new(),
        }
    }

    pub(crate) fn and(mut self, others: impl IntoIterator<Item = Origin>) -> Self {
        self.others.extend(others);
        self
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
        if let Reason::Internal(what)
        | Reason::Ability(what)
        | Reason::GameContent(what)
        | Reason::TableContent { why: what, .. }
        | Reason::BeatContent { why: what, .. }
        | Reason::StateContent { why: what, .. }
        | Reason::Widget { why: what, .. }
        | Reason::Animation { why: what, .. } = self.reason
        {
            formatter.write_str(" (")?;
            formatter.write_str(what)?;
            formatter.write_str(")")?;
        }
        if let Reason::TableContent { field, at, .. } = self.reason {
            formatter.write_str(if field { " at field " } else { " at row " })?;
            std::fmt::Display::fmt(&at, formatter)?;
        }
        if let Reason::BeatContent { beat, .. } = self.reason {
            formatter.write_str(" at beat ")?;
            std::fmt::Display::fmt(&beat, formatter)?;
        }
        // Counted from one, as rows are.
        if let Reason::StateContent { state, .. } = self.reason {
            formatter.write_str(" at state ")?;
            std::fmt::Display::fmt(&state.saturating_add(1), formatter)?;
        }
        if let Reason::Widget { node, .. } = self.reason {
            formatter.write_str(" at control ")?;
            std::fmt::Display::fmt(&node, formatter)?;
        }
        if let Reason::Animation { part, .. } = self.reason
            && part != 0
        {
            formatter.write_str(" at part ")?;
            std::fmt::Display::fmt(&part, formatter)?;
        }
        Ok(())
    }
}

impl std::error::Error for Refusal {}

/// Every reason one compilation was refused, in the order they were found.
/// Never empty. With them, what the author should look at besides.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refusals {
    errors: Vec<Refusal>,
    warnings: Vec<Warning>,
}

impl Refusals {
    pub fn all(&self) -> &[Refusal] {
        &self.errors
    }

    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// The same, saying `warnings` too.
    pub(crate) fn with(mut self, warnings: &[Warning]) -> Self {
        self.warnings.extend_from_slice(warnings);
        self
    }
}

impl From<Refusal> for Refusals {
    fn from(one: Refusal) -> Self {
        Self {
            errors: Vec::from([one]),
            warnings: Vec::new(),
        }
    }
}

impl std::fmt::Display for Refusals {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (at, refusal) in self.errors.iter().enumerate() {
            if at > 0 {
                formatter.write_str("\n")?;
            }
            std::fmt::Display::fmt(refusal, formatter)?;
        }
        Ok(())
    }
}

impl std::error::Error for Refusals {}
