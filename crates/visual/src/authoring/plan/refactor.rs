//! The changes to a document's declarations that can be planned.

use crate::authoring::{Loans, Placing, Use, Whose};
use crate::catalog::Offer;
use crate::document::{DocumentData, DocumentId, GraphId};
use crate::graph::{DataType, Endpoint, Kind, Literal, NodeId, Position, SymbolId};
use crate::semantic::relations::Calculations;
use crate::semantic::{
    Access, AnimationEdit, Carries, Edges, Exported, Held, Origin, PartId, Scope, Settings,
    Visibility, WidgetEdit,
};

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
    /// Place the operator nodes that compute a formula typed as text.
    Express {
        graph: GraphId,
        formula: Box<str>,
        position: Position,
    },
    CreateVariable {
        scope: Scope,
        ty: DataType,
    },
    /// A value of the document, the same wherever it is read.
    CreateConstant(DataType),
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
    /// Shows a member of a class in Godot, or stops showing it.
    SetExport {
        id: SymbolId,
        export: Option<Box<Exported>>,
    },
    DeleteVariable(SymbolId),
    DuplicateVariable(SymbolId),
    CreateFunction,
    /// A new function of a class, made where the class's code is open.
    CreateMethod(SymbolId),
    /// Give a class the function that makes it what it is.
    Construct(SymbolId),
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
    /// A table of rows of the structure.
    CreateTable(SymbolId),
    /// A timeline that each object of the class has.
    CreateTimeline(SymbolId),
    /// A conversation, empty.
    CreateDialogue,
    /// A state tree of one root state.
    CreateStateTree,
    CreateQuery,
    /// A widget of one root control.
    CreateWidget,
    /// A state machine of one state.
    CreateAnimation,
    /// One command on a widget.
    EditWidget {
        id: SymbolId,
        edit: WidgetEdit,
    },
    /// Put in the widget `id` an instance of the widget `of`, of this document or of another,
    /// which is imported in the same step when nothing of this document names it yet.
    NestWidget {
        id: SymbolId,
        parent: PartId,
        at: Option<usize>,
        of: Origin,
        name: Box<str>,
        anchors: Edges,
        offsets: Edges,
    },
    /// One command on a state machine.
    EditAnimation {
        id: SymbolId,
        edit: AnimationEdit,
    },
    /// The table of the items of the game, with the structure whose fields the compiler reads.
    CreateItems,
    /// The tables of the quests of the game, with the structures the compiler reads.
    CreateQuests,
    /// The tables of the attributes, tags and effects of the game, with the structures the compiler reads.
    CreateRules,
    /// The tables of the bag, slots, kits, rewards, events and levels of the game, with the structures the compiler reads.
    CreateHost,
    /// Give the structure of a table of the game made before some of its columns
    /// those it lacks.
    CompleteFields {
        id: SymbolId,
    },
    /// Another name for one row of a table, with the functions that tables of other
    /// documents of the project name, whose ports follow it too.
    RenameRow {
        table: SymbolId,
        row: usize,
        name: Box<str>,
        calculations: Calculations,
    },
    /// Other rows for a table, or other tracks and keys for a timeline.
    SetContent {
        id: SymbolId,
        what: Box<Held>,
    },
    CreateEnumeration,
    CreateSignal {
        owner: Option<SymbolId>,
    },
    CreateClass,
    CreateInterface,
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
    /// Say that a field of texts names rows of the table of a structure, or
    /// that it names none.
    SetRowLink {
        id: SymbolId,
        field: SymbolId,
        of: Option<SymbolId>,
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
    /// Say that a member variable or a function should not be used any more,
    /// with what to use instead, or take that back.
    SetDeprecated {
        id: SymbolId,
        note: Option<Box<str>>,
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
    /// Say whether a class is only there to be inherited from.
    SetAbstract {
        class: SymbolId,
        is_abstract: bool,
    },
    /// Say whether a class is the graph of an ability.
    SetAbility {
        class: SymbolId,
        ability: bool,
    },
    /// Say whether a class has an interface. It is given the functions it
    /// lacks.
    Implement {
        class: SymbolId,
        interface: SymbolId,
        has: bool,
    },
    /// Give a variable a class inherits another beginning in it, or take back
    /// the one it was given.
    SetStart {
        class: SymbolId,
        member: SymbolId,
        value: Option<Literal>,
    },
    /// State what the document is to the project it belongs to.
    Configure(Settings),
    /// Make a class extend one of the engine, taken in the same step.
    Extend {
        class: SymbolId,
        base: Box<Offer>,
    },
    SetOverride {
        function: SymbolId,
        target: Option<SymbolId>,
    },
    /// Give a class its own function in place of one it inherits.
    Override {
        class: SymbolId,
        inherited: crate::authoring::Inherited,
    },
    /// Take the members of an imported class as that class offers them now.
    UpdateImport {
        id: SymbolId,
        interface: crate::authoring::Interface,
    },
    /// Keep a class or a member of the engine.
    Take(Box<Offer>),
    /// Keep a member of the engine and place a node that uses it.
    Use(Box<Use>),
    /// Put a node that has a meaning in the place of one that has none.
    Replace {
        graph: GraphId,
        node: NodeId,
        kind: Kind,
    },
    /// Place the nodes that use something of the project.
    Place(Box<Placing>),
    /// A new class for what a scene is.
    Derive {
        name: String,
        base: Whose,
    },
    /// Take the members of the engine again as a catalog states them now.
    UpdateNatives(Vec<Offer>),
    /// Adds a function to what the document knows of an object that is not its
    /// own, with the signature its author gives it. It is called by its name.
    Declare(SymbolId),
    /// Declare whether a function is called for its results alone.
    SetPurity {
        id: SymbolId,
        purity: crate::semantic::Purity,
    },
    /// Declare whether a function of a class needs an instance of it.
    SetReceiver {
        id: SymbolId,
        receiver: crate::semantic::Receiver,
    },
    /// Turn off the mark that left a function open to scripts.
    SetDispatch {
        id: SymbolId,
        dispatch: crate::semantic::Dispatch,
    },
    /// Say whether the games of others can ask for a function, and how.
    SetRemote {
        id: SymbolId,
        remote: Option<crate::semantic::Remote>,
    },
    /// Take the functions of another document that belong to no class.
    ImportLibrary {
        document: DocumentId,
        name: String,
    },
    /// Hold types or macros of another document, or take them again as they
    /// are there now.
    Borrow(Box<Loans>),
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

impl Refactor {
    /// The graph whose nodes it changes, if it is about one.
    pub(super) const fn graph(&self) -> Option<GraphId> {
        match self {
            Self::Express { graph, .. }
            | Self::Promote { graph, .. }
            | Self::Extract { graph, .. }
            | Self::ExpandNode { graph, .. }
            | Self::Split { graph, .. }
            | Self::Recombine { graph, .. }
            | Self::ReplaceNode { graph, .. } => Some(*graph),
            _ => None,
        }
    }
}
