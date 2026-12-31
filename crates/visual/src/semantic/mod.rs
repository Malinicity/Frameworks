//! Declarations a document owns: variables, functions and their signatures,
//! nominal types, signals, classes and macros.
//!
//! Declarations are typed authoring data with persistent identities. They are
//! resolved statically into node contracts and diagnostics, the input a future
//! ahead-of-time compiler needs. Nothing in this crate evaluates them.

mod admission;
pub mod calculation;
mod classes;
mod completeness;
mod content;
mod every;
mod exported;
mod interface;
mod native;
mod notation;
mod promises;
mod receivers;
pub mod relations;
mod remote;
mod resolve;
mod settings;
mod signals;
mod source;
mod types;
mod unknown;
mod values;

pub(crate) use admission::Need;
pub use admission::{SymbolError, valid_identifier};
pub use classes::unqualified;
pub use content::{
    ACTS, Act, ActPart, Answer, AskPart, Beat, CHECKS, CellError, CellFault, Check, Clock, Content,
    ContentError, Curve, Dialogue, Field, Gate, Held, Key, Lanes, LineMark, MAX_ASKED, MAX_BEATS,
    MAX_CHECKS, MAX_KEYS, MAX_LANES, MAX_LINE, MAX_OFFERS, MAX_PATH_TASKS, MAX_QUEUED_ACTIONS,
    MAX_ROWS, MAX_STATE_RULES, MAX_STATE_TAGS, MAX_STATE_TASKS, MAX_STATES, MAX_TRACKS,
    MAX_TREE_DEPTH, MAX_TREE_VARIABLES, Offer, PICKS_OF_CHILD, PRIORITIES, Part, REMOVED, Row,
    RulePriority, SCORES, STATES, StateTree, TAG_ASKS, Table, TagAsk, TagGroup, Then, Timeline,
    Track, TrackSort, TreeField, TreeLink, TreeNeed, TreePick, TreeRule, TreeScore, TreeState,
    TreeTask, TreeUse, TreeValue, TreeVariable, TreeWhen, VARIABLE_KINDS, VariablePart, WHENS,
    Weight, is_row_name,
};
pub use content::{Amount, CellRef, Compare, MAX_STATE_COMPARES, TreeCompare};
pub use content::{
    Animation, AnimationCondition, AnimationCurve, AnimationEdit, AnimationError, AnimationFault,
    AnimationLayer, AnimationMotion, AnimationNotify, AnimationParameter, AnimationState,
    AnimationTransition, BlendAxes, BlendPoint, BlendSpace, CurveKey, LayerWeight,
    MAX_ANIMATION_CURVES, MAX_ANIMATION_LAYERS, MAX_ANIMATION_NOTIFIES, MAX_ANIMATION_PARAMETERS,
    MAX_ANIMATION_STATES, MAX_ANIMATION_TRANSITIONS, MAX_BLEND_POINTS, MAX_CROSSFADE,
    MAX_CURVE_KEYS, MAX_FILTER_TRACKS, MAX_MARK_TIME, MAX_PLAYER_PATH, ParameterValue, PartId,
    RootMotion, TransitionDraft,
};
pub use content::{
    Area, Areas, ClassSettings, Edges, Extent, Focus, FocusMode, Follow, Grip, MAX_GRID_COLUMNS,
    MAX_WIDGET_DEPTH, MAX_WIDGET_ITEMS, MAX_WIDGET_NODES, Margins, MouseFilter, ScrollBar,
    SizeFlags, Sizing, TextAlign, TextValign, TextureFile, ThemeFile, ValueRange, Widget,
    WidgetClass, WidgetEdit, WidgetError, WidgetFault, WidgetGesture, WidgetNode, WidgetProperty,
    WidgetSide, WidgetSignal,
};
pub use content::{BlendAxis, BlendSync, Comparison, StateAlias, transition_sources};
pub use content::{
    CURVES, FROM, GENERATORS, MAX_QUERY_POINTS, MAX_QUERY_TESTS, MEASURES, Measure, PICKS, Query,
    QueryCurve, QueryField, QueryGenerator, QueryPick, QueryTest, SPACES, TestPart,
};
pub use content::{GameTask, MAX_TASK_VALUES, Watch, WatchPart};
pub use content::{ITEM_CELL, ITEM_CELL_HINT};
pub use content::{RowFault, RowIndex, RowKind, RowPlace, RowRef, RowWrong};
pub use exported::{Accessors, Exported, Hint, Layers, MAX_FLAGS, Range};
pub use interface::{Origin, Shape, Taken, TakenPort};
pub use native::{
    Dispatch, Holding, Index, MAX_DOMAIN, MAX_NATIVE_NAME, Native, NativeMember, NativeSort,
    Passing, Receiver, Requirement, Route, Width, is_scripting, is_scripting_class,
};
pub use promises::ClassSort;
pub use remote::{Caller, PEER, Remote, SENT, Transfer};
pub use resolve::{Command, FINISHED, FOUND, SOURCE_LOST, TIMED_OUT, UPDATED};
pub use settings::{LIBRARY, MAX_MARKS, Mark, Settings};
pub use signals::{carried, signal_name};
pub use source::Source;
pub use types::{
    Carries, Case, Class, Enumeration, Import, MAX_CASES, MAX_FIELDS, Macro, RowLink, Signal,
    Structure, Tunnel,
};
pub(crate) use unknown::share;
pub use unknown::{Keeper, MAX_UNKNOWN, Unknown};

use crate::document::GraphId;
use crate::graph::{DataType, Literal, SymbolId};

/// Top-level declarations admitted in one document, of all kinds together.
pub const MAX_SYMBOLS: usize = 4_096;
/// The function of a class that makes its objects what they are before they
/// are ready.
pub const CONSTRUCTION: &str = "Construction";

pub use crate::graph::{MAX_PARAMETERS, MAX_PORTS};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Access {
    #[default]
    ReadWrite,
    ReadOnly,
}

impl Access {
    pub const ALL: [Self; 2] = [Self::ReadWrite, Self::ReadOnly];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ReadWrite => "Read and write",
            Self::ReadOnly => "Read only",
        }
    }
}

impl std::fmt::Display for Access {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

/// From where a class member may be used.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Visibility {
    #[default]
    Public,
    /// The declaring class and the classes that inherit from it.
    Protected,
    /// The declaring class only.
    Private,
}

impl Visibility {
    pub const ALL: [Self; 3] = [Self::Public, Self::Protected, Self::Private];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Public => "Public",
            Self::Protected => "Protected",
            Self::Private => "Private",
        }
    }
}

impl std::fmt::Display for Visibility {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

/// Whether calling a function may change anything.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Purity {
    /// Its call takes a place in execution.
    #[default]
    Impure,
    /// It is called for its results alone, and changes nothing outside its
    /// own locals.
    Pure,
    /// It may suspend what calls it, which goes on when it ends. It runs only
    /// for the object that calls it, from what may wait.
    Waits,
}

/// Where a variable is declared, which decides where it is visible.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Scope {
    /// A member of the document itself, visible from every graph.
    #[default]
    Member,
    /// Visible only from the body of this function.
    Local(SymbolId),
    /// A member of this class, visible as its visibility allows.
    Class(SymbolId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Variable {
    pub id: SymbolId,
    pub name: Box<str>,
    /// States the declared type, with or without a value.
    pub default: Literal,
    pub access: Access,
    pub scope: Scope,
    pub visibility: Visibility,
    /// How Godot shows it, for a member of a class.
    pub export: Option<Box<Exported>>,
    /// Why it should not be used any more, with what to use instead: empty
    /// when its author only marked it. `None` while it is current.
    pub deprecated: Option<Box<str>>,
}

impl Variable {
    pub const fn ty(&self) -> DataType {
        self.default.data_type()
    }

    /// Whether every read of this variable is in its own document, so that it
    /// may start without a value and be checked where it is read. Anything
    /// else can be read by code this document does not hold.
    pub(crate) const fn answered_where_read(&self) -> bool {
        matches!(self.scope, Scope::Local(_)) || matches!(self.visibility, Visibility::Private)
    }
}

/// A parameter, a result or a field. Its identity names the pin it becomes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Port {
    pub id: SymbolId,
    pub name: Box<str>,
    /// States the declared type, with or without a value. For a parameter the
    /// value is used when a call leaves its input unconnected.
    pub default: Literal,
}

impl Port {
    pub const fn ty(&self) -> DataType {
        self.default.data_type()
    }
}

/// A function and the graph that holds its body. Its name is that graph's
/// name, qualified by the class name when a class owns it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Function {
    pub id: SymbolId,
    pub graph: GraphId,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    /// The class that declares it, or `None` for the document itself.
    pub owner: Option<SymbolId>,
    pub visibility: Visibility,
    /// The inherited function this one replaces.
    pub overrides: Option<SymbolId>,
    pub purity: Purity,
    /// Whether it needs an instance of the class that declares it.
    pub receiver: Receiver,
    pub dispatch: Dispatch,
    /// What lets the games of others ask for it.
    pub remote: Option<Remote>,
    /// As that of a variable.
    pub deprecated: Option<Box<str>>,
}

impl Function {
    /// A public function of the document itself, without parameters.
    pub const fn new(id: SymbolId, graph: GraphId) -> Self {
        Self {
            id,
            graph,
            inputs: Vec::new(),
            outputs: Vec::new(),
            owner: None,
            visibility: Visibility::Public,
            overrides: None,
            purity: Purity::Impure,
            receiver: Receiver::Instance,
            dispatch: Dispatch::Project,
            remote: None,
            deprecated: None,
        }
    }

    /// The class an instance of which it runs as.
    pub fn runs_for(&self) -> Option<SymbolId> {
        self.owner.filter(|_| self.receiver == Receiver::Instance)
    }

    /// Whether what it says of itself can be true at once: only what an
    /// instance runs is replaced by its class, by a script or is waited for.
    fn agrees(&self) -> bool {
        let first = self.overrides.is_none();
        let alone = self.receiver == Receiver::Static;
        let open = self.dispatch == Dispatch::Scripts;
        let waits = self.purity == Purity::Waits;
        let single = !alone && !open && !waits;
        let asked = self.remote.is_none()
            || (single && first && self.owner.is_some() && self.purity == Purity::Impure);
        asked
            && (single
                || (self.owner.is_some()
                    && first
                    && u8::from(alone) + u8::from(open) + u8::from(waits) == 1))
    }

    /// Leave it to its class alone: what only an instance of one class, and
    /// nothing in its place, could do is given up.
    pub(crate) fn settle(&mut self) {
        self.dispatch = Dispatch::Project;
        self.remote = None;
        if self.purity == Purity::Waits {
            self.purity = Purity::Impure;
        }
    }
}

/// Every declaration of a document, each list in ascending identity order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Symbols {
    pub variables: Vec<Variable>,
    pub functions: Vec<Function>,
    pub structures: Vec<Structure>,
    pub enumerations: Vec<Enumeration>,
    pub signals: Vec<Signal>,
    pub classes: Vec<Class>,
    pub imports: Vec<Import>,
    pub macros: Vec<Macro>,
    pub contents: Vec<Content>,
    pub natives: Vec<Native>,
    pub settings: Settings,
    pub unknown: Unknown,
}

fn find<T>(items: &[T], id: SymbolId, of: impl Fn(&T) -> SymbolId) -> Option<&T> {
    items.iter().find(|item| of(item) == id)
}

impl Symbols {
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many top-level declarations the table holds.
    pub fn len(&self) -> usize {
        self.variables.len()
            + self.functions.len()
            + self.structures.len()
            + self.enumerations.len()
            + self.signals.len()
            + self.classes.len()
            + self.imports.len()
            + self.macros.len()
            + self.contents.len()
            + self.natives.len()
    }

    pub fn variable(&self, id: SymbolId) -> Option<&Variable> {
        find(&self.variables, id, |item| item.id)
    }

    pub fn function(&self, id: SymbolId) -> Option<&Function> {
        find(&self.functions, id, |item| item.id)
    }

    pub fn structure(&self, id: SymbolId) -> Option<&Structure> {
        find(&self.structures, id, |item| item.id)
    }

    pub fn enumeration(&self, id: SymbolId) -> Option<&Enumeration> {
        find(&self.enumerations, id, |item| item.id)
    }

    pub fn signal(&self, id: SymbolId) -> Option<&Signal> {
        find(&self.signals, id, |item| item.id)
    }

    pub fn class(&self, id: SymbolId) -> Option<&Class> {
        find(&self.classes, id, |item| item.id)
    }

    pub fn import(&self, id: SymbolId) -> Option<&Import> {
        find(&self.imports, id, |item| item.id)
    }

    pub fn expansion(&self, id: SymbolId) -> Option<&Macro> {
        find(&self.macros, id, |item| item.id)
    }

    pub fn content(&self, id: SymbolId) -> Option<&Content> {
        find(&self.contents, id, |item| item.id)
    }

    /// The names of the classes a build registers for these declarations: the
    /// classes, the widgets and the class of the free functions. The engine
    /// has them too once built, so they are not told apart from its own.
    pub fn registered(&self) -> impl Iterator<Item = &str> {
        let classes = self.classes.iter().map(|held| &*held.name);
        let widgets = self.contents.iter().filter(|held| held.widget().is_some());
        let widgets = widgets.map(|held| &*held.name);
        classes
            .chain(widgets)
            .chain(std::iter::once(self.settings.library()))
    }

    /// The name of the row that `number` stands for, in the table of the structure
    /// a condition or an act `reads`.
    pub fn row_name(&self, reads: (&str, u32), number: u32) -> Option<&str> {
        let (of, first) = reads;
        let at = usize::try_from(number.checked_sub(first)?).ok()?;
        let held = self.contents.iter().find_map(|held| match &held.what {
            Held::Table(table) => self
                .structure(table.of)
                .is_some_and(|structure| table.source.is_here() && *structure.name == *of)
                .then_some(table),
            _ => None,
        })?;
        Some(&held.rows.get(at)?.name)
    }

    /// The structure that declares `field`, with the field.
    pub fn field(&self, field: SymbolId) -> Option<(&Structure, &Port)> {
        self.structures.iter().find_map(|structure| {
            let found = structure.fields.iter().find(|port| port.id == field)?;
            Some((structure, found))
        })
    }

    /// The function whose body is `graph`.
    pub fn function_of(&self, graph: GraphId) -> Option<&Function> {
        self.functions
            .iter()
            .find(|function| function.graph == graph)
    }

    /// The macro or collapsed graph whose body is `graph`.
    pub fn macro_of(&self, graph: GraphId) -> Option<&Macro> {
        self.macros.iter().find(|item| item.graph == graph)
    }

    pub fn members(&self) -> impl Iterator<Item = &Variable> {
        self.variables
            .iter()
            .filter(|variable| variable.scope == Scope::Member)
    }

    pub fn locals(&self, function: SymbolId) -> impl Iterator<Item = &Variable> {
        self.variables
            .iter()
            .filter(move |variable| variable.scope == Scope::Local(function))
    }

    /// Whether `id` names a top-level declaration, a field or a case: anything
    /// a node can refer to.
    pub fn declares(&self, id: SymbolId) -> bool {
        self.variable(id).is_some()
            || self.function(id).is_some()
            || self.structure(id).is_some()
            || self.enumeration(id).is_some()
            || self.signal(id).is_some()
            || self.class(id).is_some()
            || self.import(id).is_some()
            || self.taken(id).is_some()
            || self.native(id).is_some()
            || self.native_member(id).is_some()
            || self.expansion(id).is_some()
            || self.content(id).is_some()
            || self.field(id).is_some()
    }
}
