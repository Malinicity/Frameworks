//! The changes to a document's declarations that can be planned.

use crate::document::{DocumentData, DocumentId, GraphId};
use crate::graph::{DataType, Endpoint, Kind, Literal, NodeId, SymbolId};
use crate::semantic::{Access, Carries, Scope, Visibility};

/// A parameter, result or field as an editor proposes it. `id` names the port
/// it continues; `None` declares a new one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PortDraft {
    pub id: Option<SymbolId>,
    pub name: String,
    pub default: Literal,
}

/// An enumeration case as an editor proposes it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CaseDraft {
    pub id: Option<SymbolId>,
    pub name: String,
}

/// A macro tunnel as an editor proposes it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TunnelDraft {
    pub id: Option<SymbolId>,
    pub name: String,
    pub carries: Carries,
}

/// What a selection of nodes is turned into.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Extraction {
    /// A graph that belongs to the one it came from and is used once.
    Collapse,
    /// A declared function, called from where the nodes were.
    Function,
    /// A reusable macro, used where the nodes were.
    Macro,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refactor {
    CreateVariable {
        scope: Scope,
        ty: DataType,
    },
    RenameVariable {
        id: SymbolId,
        name: String,
    },
    /// Changes the type and resets the default to that type's.
    RetypeVariable {
        id: SymbolId,
        ty: DataType,
    },
    SetDefault {
        id: SymbolId,
        value: Literal,
    },
    SetAccess {
        id: SymbolId,
        access: Access,
    },
    DeleteVariable(SymbolId),
    DuplicateVariable(SymbolId),
    CreateFunction,
    DeleteFunction(SymbolId),
    DuplicateFunction(SymbolId),
    SetSignature {
        id: SymbolId,
        inputs: Vec<PortDraft>,
        outputs: Vec<PortDraft>,
    },
    /// Declare a member variable for a data pin and connect the two through
    /// a new Get node (for an input) or Set node (for an output).
    Promote {
        graph: GraphId,
        endpoint: Endpoint,
        output: bool,
    },
    CreateStructure,
    CreateEnumeration,
    CreateSignal {
        owner: Option<SymbolId>,
    },
    CreateClass,
    CreateMacro,
    /// Makes the document equal to a merged version of itself.
    Adopt(Box<DocumentData>),
    /// Renames a structure, enumeration, signal, class, import, field or case.
    /// Functions and macros are renamed with their graph.
    Rename {
        id: SymbolId,
        name: String,
    },
    SetFields {
        id: SymbolId,
        fields: Vec<PortDraft>,
    },
    SetCases {
        id: SymbolId,
        cases: Vec<CaseDraft>,
    },
    SetParameters {
        id: SymbolId,
        parameters: Vec<PortDraft>,
    },
    SetTunnels {
        id: SymbolId,
        inputs: Vec<TunnelDraft>,
        outputs: Vec<TunnelDraft>,
    },
    /// Deletes a structure, enumeration, signal, class, import or macro,
    /// together with what only exists as part of it.
    Delete(SymbolId),
    /// Copies a structure, enumeration, signal, class or macro under new
    /// identities.
    Duplicate(SymbolId),
    SetVisibility {
        id: SymbolId,
        visibility: Visibility,
    },
    /// Moves a variable, function or signal into a class, or out of one.
    SetOwner {
        id: SymbolId,
        owner: Option<SymbolId>,
    },
    Reparent {
        class: SymbolId,
        base: Option<SymbolId>,
    },
    SetOverride {
        function: SymbolId,
        target: Option<SymbolId>,
    },
    /// Take the members of an imported class as that class offers them now.
    UpdateImport {
        id: SymbolId,
        interface: crate::authoring::Interface,
    },
    /// Declare whether a function is called for its results alone.
    SetPurity {
        id: SymbolId,
        purity: crate::semantic::Purity,
    },
    Import {
        document: DocumentId,
        symbol: SymbolId,
        name: String,
    },
    /// Moves the selected nodes into a body of their own and leaves one node
    /// in their place, connected across the same boundary.
    Extract {
        graph: GraphId,
        nodes: Vec<NodeId>,
        into: Extraction,
    },
    /// Replaces one use of a macro or collapsed graph with its nodes.
    ExpandNode {
        graph: GraphId,
        node: NodeId,
    },
    /// Puts a Make node before a structure input, or a Break node after a
    /// structure output.
    Split {
        graph: GraphId,
        endpoint: Endpoint,
        output: bool,
    },
    /// Removes a Make or Break node that only stands for its whole value.
    Recombine {
        graph: GraphId,
        node: NodeId,
    },
    /// Replaces a node with one of another kind, keeping the connections whose
    /// pin and type the new kind also has.
    ReplaceNode {
        graph: GraphId,
        node: NodeId,
        kind: Kind,
    },
}
