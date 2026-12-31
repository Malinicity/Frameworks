//! What a document holds as data: tables of rows, timelines of keys,
//! dialogues, state trees, queries, widget trees and animation state machines.
//!
//! Only a table can be taken from another document: it keeps no rows here and
//! reads those of the document that declares it. What the others give crosses as
//! the result of a function.

mod animation;
mod cell;
mod dialogue;
mod query;
mod rows;
mod sheet;
mod timeline;
mod tree;
mod widget;

pub use animation::{
    Animation, AnimationCondition, AnimationCurve, AnimationEdit, AnimationError, AnimationFault,
    AnimationLayer, AnimationMotion, AnimationNotify, AnimationParameter, AnimationState,
    AnimationTransition, BlendAxes, BlendPoint, BlendSpace, CurveKey, LayerWeight,
    MAX_ANIMATION_CURVES, MAX_ANIMATION_LAYERS, MAX_ANIMATION_NOTIFIES, MAX_ANIMATION_PARAMETERS,
    MAX_ANIMATION_STATES, MAX_ANIMATION_TRANSITIONS, MAX_BLEND_POINTS, MAX_CROSSFADE,
    MAX_CURVE_KEYS, MAX_FILTER_TRACKS, MAX_MARK_TIME, MAX_PLAYER_PATH, ParameterValue, RootMotion,
    TransitionDraft,
};
pub use animation::{BlendAxis, BlendSync, Comparison, StateAlias, transition_sources};
pub use widget::{
    Area, Areas, ClassSettings, Edges, Extent, Focus, FocusMode, Follow, Grip, MAX_GRID_COLUMNS,
    MAX_WIDGET_DEPTH, MAX_WIDGET_ITEMS, MAX_WIDGET_NODES, Margins, MouseFilter, ScrollBar,
    SizeFlags, Sizing, TextAlign, TextValign, TextureFile, ThemeFile, ValueRange, Widget,
    WidgetClass, WidgetEdit, WidgetError, WidgetFault, WidgetGesture, WidgetNode, WidgetProperty,
    WidgetSide, WidgetSignal,
};
pub use widget::{ITEM_CELL, ITEM_CELL_HINT};

pub use cell::CellRef;
pub use dialogue::{
    ACTS, Act, Answer, Beat, CHECKS, Check, Dialogue, Field, Gate, LineMark, MAX_ASKED, MAX_BEATS,
    MAX_CHECKS, MAX_LINE, MAX_OFFERS, MAX_QUEUED_ACTIONS, Offer, Part, STATES, Then,
};
pub use query::{
    CURVES, FROM, GENERATORS, MAX_QUERY_POINTS, MAX_QUERY_TESTS, MEASURES, Measure, PICKS, Query,
    QueryCurve, QueryField, QueryGenerator, QueryPick, QueryTest, SPACES, TestPart,
};
pub(crate) use rows::carried;
pub use rows::{RowFault, RowIndex, RowKind, RowPlace, RowRef, RowWrong};
pub use sheet::{CellError, CellFault};
pub use timeline::{
    Clock, Curve, Key, Lanes, MAX_KEYS, MAX_LANES, MAX_TRACKS, Timeline, Track, TrackSort,
};
pub use tree::{
    ActPart, AskPart, MAX_PATH_TASKS, MAX_STATE_RULES, MAX_STATE_TAGS, MAX_STATE_TASKS, MAX_STATES,
    MAX_TREE_DEPTH, MAX_TREE_VARIABLES, PICKS_OF_CHILD, PRIORITIES, REMOVED, RulePriority, SCORES,
    StateTree, TAG_ASKS, TagAsk, TagGroup, TreeField, TreeLink, TreeNeed, TreePick, TreeRule,
    TreeScore, TreeState, TreeTask, TreeUse, TreeValue, TreeVariable, TreeWhen, VARIABLE_KINDS,
    VariablePart, WHENS, Weight,
};
pub use tree::{Amount, Compare, MAX_STATE_COMPARES, TreeCompare};
pub use tree::{GameTask, MAX_TASK_VALUES, Watch, WatchPart};

use super::Source;
use crate::graph::{DataType, Literal, SymbolId};
use std::collections::BTreeSet;

pub const MAX_ROWS: usize = 4096;
const MAX_NAME: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Content {
    pub id: SymbolId,
    pub name: Box<str>,
    pub what: Held,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Held {
    Table(Table),
    Timeline(Timeline),
    Dialogue(Dialogue),
    StateTree(StateTree),
    Query(Query),
    Widget(Widget),
    Animation(Animation),
}

/// Which part of one content something is, for as long as it is in it.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct PartId(pub u32);

/// Rows of one structure, each found by its name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Table {
    pub of: SymbolId,
    pub rows: Vec<Row>,
    /// `Elsewhere` for a table of another document: it holds no rows, and
    /// names no parts.
    pub source: Source,
}

/// The value lists only what differs from the fields of the structure, so a
/// field added later starts in every row as it is declared.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub name: Box<str>,
    pub value: Literal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContentError {
    TooManyRows,
    /// Empty, too long, or with characters that cannot be written.
    RowName,
    RepeatedRow,
    /// A table of another document holds rows of its own.
    BorrowedRows,
    /// A row is not a value of the structure of its table.
    RowType,
    TooManyTracks,
    TooManyKeys,
    Length,
    /// It would begin again without end.
    EndlessTurn,
    /// A key is outside of the length of its timeline.
    KeyTime,
    /// Two keys give a value to the same moment.
    RepeatedKey,
    /// Keys or tracks out of order, or with an identity that is not theirs.
    Identity,
    TooManyBeats,
    /// A beat has no text to say, goes where there is no beat, or asks for what cannot be.
    Beat,
    /// A beat that offers answers offers at least one and at most sixteen.
    Offers,
    /// An answer or a branch asks no conditions, or more than it can.
    Conditions,
    /// Actions and branches that lead back to themselves would never give control back.
    ActionCycle,
    /// A run of actions queues more than the game takes at once.
    ActionLimit,
    /// A trade shares its run with another action, or is not followed by a line or the end.
    TradeAlone,
    TooManyStates,
    StateName,
    RepeatedState,
    /// A state is not under one of the ones before it.
    StateOrder,
    StateDepth,
    StateTasks,
    StateRule,
    StateTag,
    /// A state asks a tag as a condition instead of under the tags it requires.
    StateAsks,
    StateVariable,
    StateRuns,
    StateId,
    QueryPoints,
    QueryTest,
    QueryPick,
    QueryId,
    Widget(WidgetError),
    Animation(AnimationError),
}

impl ContentError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::TooManyRows => "A table holds at most 4096 rows.",
            Self::BorrowedRows => "A table of another document holds no rows of its own.",
            Self::RowName => "A row name has 1–64 characters, without control characters.",
            Self::RepeatedRow => "Another row of the table already has that name.",
            Self::RowType => "A row does not hold a value of the structure of its table.",
            Self::TooManyTracks => {
                "A timeline holds at most 24 tracks, and 240 over its life. Duplicate it to begin again."
            }
            Self::TooManyKeys => "A track holds at most 256 keys.",
            Self::Length => "The length is a number of seconds that is not negative.",
            Self::EndlessTurn => "A timeline that repeats needs a length above zero.",
            Self::KeyTime => "A key is between the start and the length of its timeline.",
            Self::RepeatedKey => "Two keys of a track cannot give a value at the same time.",
            Self::Identity => {
                "Each track and key has a number of its own, below tracks= or keys=, and the keys of a track are in order of time."
            }
            Self::TooManyBeats => "A dialogue holds at most 512 beats.",
            Self::Beat => {
                "A beat says something up to 512 characters, goes to a beat that exists and asks for something that can be."
            }
            Self::Offers => "A beat offers between one and sixteen answers.",
            Self::Conditions => "An answer or a branch asks from 1 to 8 conditions.",
            Self::ActionCycle => {
                "Actions and branches cannot lead back to themselves without a line, an answer or a wait."
            }
            Self::ActionLimit => "Actions that follow each other without a stop are at most 64.",
            Self::TradeAlone => {
                "A trade is the only action of its run, and a line or the end follows it."
            }
            Self::TooManyStates => "A state tree holds at most 128 states.",
            Self::StateName => "A state name has 1–64 characters, without control characters.",
            Self::RepeatedState => "Another state of the tree already has that name.",
            Self::StateOrder => "Every state but the first is under one written before it.",
            Self::StateDepth => "A tree is at most 8 levels deep.",
            Self::StateTasks => {
                "A state holds at most 8 tasks, named or of zero or more seconds, and a path 16."
            }
            Self::StateRule => {
                "A state holds at most 16 rules, each to a state, after zero or more seconds or on a named event."
            }
            Self::StateAsks => "A state asks tags under Requires, not as a condition.",
            Self::StateTag => {
                "A tag is words that start with a capital, joined by dots, such as State.Stunned."
            }
            Self::StateVariable => {
                "A tree holds at most 32 variables with different names; a state needs or writes a flag or a number, and a query writes a place."
            }
            Self::StateRuns => "A state that runs another tree holds no states of its own.",
            Self::StateId => {
                "The parts of the tree cannot be told apart: identities ran out or repeat."
            }
            Self::QueryPoints => "A query makes between 1 and 256 points, from numbers above zero.",
            Self::QueryTest => {
                "A test keeps a range from low to high, a radius above zero, heights and weight of zero or more; height needs a 3D query."
            }
            Self::QueryPick => "A query keeps at least one point, or a percent from 1 to 100.",
            Self::QueryId => {
                "The tests of the query cannot be told apart: identities ran out or repeat."
            }
            Self::Widget(error) => error.message(),
            Self::Animation(error) => error.message(),
        }
    }
}

/// Whether a row can be found by this name.
pub fn is_row_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= MAX_NAME && !name.chars().any(char::is_control)
}

impl Table {
    pub fn row(&self, name: &str) -> Option<&Row> {
        self.rows.iter().find(|row| *row.name == *name)
    }

    pub fn admit(&self) -> Result<(), ContentError> {
        let borrowed = !self.source.is_here();
        if self.source.is_engine() || (borrowed && !self.rows.is_empty()) {
            return Err(ContentError::BorrowedRows);
        }
        if self.rows.len() > MAX_ROWS {
            return Err(ContentError::TooManyRows);
        }
        let mut names = BTreeSet::new();
        for row in &self.rows {
            if !is_row_name(&row.name) {
                return Err(ContentError::RowName);
            }
            if !names.insert(&*row.name) {
                return Err(ContentError::RepeatedRow);
            }
            if row.value.data_type() != DataType::Struct(self.of) {
                return Err(ContentError::RowType);
            }
        }
        Ok(())
    }
}

impl Content {
    pub const fn table(&self) -> Option<&Table> {
        match &self.what {
            Held::Table(table) => Some(table),
            _ => None,
        }
    }

    pub const fn dialogue(&self) -> Option<&Dialogue> {
        match &self.what {
            Held::Dialogue(dialogue) => Some(dialogue),
            _ => None,
        }
    }

    pub const fn state_tree(&self) -> Option<&StateTree> {
        match &self.what {
            Held::StateTree(tree) => Some(tree),
            _ => None,
        }
    }

    pub const fn query(&self) -> Option<&Query> {
        match &self.what {
            Held::Query(query) => Some(query),
            _ => None,
        }
    }

    pub const fn timeline(&self) -> Option<&Timeline> {
        match &self.what {
            Held::Timeline(timeline) => Some(timeline),
            _ => None,
        }
    }

    pub const fn widget(&self) -> Option<&Widget> {
        match &self.what {
            Held::Widget(widget) => Some(widget),
            _ => None,
        }
    }

    pub const fn animation(&self) -> Option<&Animation> {
        match &self.what {
            Held::Animation(animation) => Some(animation),
            _ => None,
        }
    }

    /// Every declaration it names: the structure of its rows, the class it
    /// belongs to or is built by, what it calls or runs, the functions its
    /// controls call and the widgets it holds. References and merging both ask
    /// here, so each sort of content answers once.
    pub(crate) fn named(&self) -> Vec<SymbolId> {
        match &self.what {
            Held::Table(table) => Vec::from([table.of]),
            Held::Timeline(timeline) => Vec::from([timeline.owner]),
            Held::Dialogue(dialogue) => dialogue.called().collect(),
            Held::StateTree(tree) => tree.named().collect(),
            Held::Query(_) => Vec::new(),
            Held::Widget(widget) => {
                let held = widget.instances().map(|(_, used)| used);
                widget.functions().chain(held).collect()
            }
            Held::Animation(animation) => animation.class.into_iter().collect(),
        }
    }

    /// Whether it names this declaration.
    pub fn mentions(&self, symbol: SymbolId) -> bool {
        self.named().contains(&symbol)
    }

    /// The class it belongs to.
    pub fn owner(&self) -> Option<SymbolId> {
        self.timeline().map(|held| held.owner)
    }

    pub fn values(&self) -> impl Iterator<Item = &Literal> {
        let rows = self.table().into_iter().flat_map(|table| &table.rows);
        rows.map(|row| &row.value)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Literal> {
        let rows = match &mut self.what {
            Held::Table(table) => table.rows.as_mut_slice(),
            _ => &mut [],
        };
        rows.iter_mut().map(|row| &mut row.value)
    }

    /// Give a copy of a timeline identities of its own from the first.
    pub(crate) fn renumber(&mut self) {
        let Held::Timeline(held) = &mut self.what else {
            return;
        };
        let mut next = 0;
        for (id, track) in (0..).zip(&mut held.tracks) {
            track.id = id;
            held.next_track = id.saturating_add(1);
            for key in &mut track.keys {
                key.id = next;
                next = next.saturating_add(1);
            }
        }
        held.next_key = next;
    }

    /// The same with the declarations it names by their new identities.
    pub fn renamed(&mut self, symbol: &impl Fn(SymbolId) -> SymbolId) {
        match &mut self.what {
            Held::Table(table) => table.of = symbol(table.of),
            Held::Timeline(timeline) => timeline.owner = symbol(timeline.owner),
            Held::Dialogue(dialogue) => dialogue.renamed(symbol),
            Held::StateTree(tree) => tree.renamed(symbol),
            Held::Widget(widget) => widget.renamed(symbol),
            Held::Animation(animation) => animation.class = animation.class.map(symbol),
            Held::Query(_) => {}
        }
        for value in self.values_mut() {
            *value = value.renamed(symbol);
        }
    }

    pub fn admit(&self) -> Result<(), ContentError> {
        match &self.what {
            Held::Table(table) => table.admit(),
            Held::Timeline(timeline) => timeline.admit(),
            Held::Dialogue(dialogue) => dialogue.admit(),
            Held::StateTree(tree) => tree.admit(),
            Held::Query(query) => query.admit(),
            Held::Widget(widget) => widget.admit().map_err(ContentError::Widget),
            Held::Animation(animation) => animation.admit().map_err(ContentError::Animation),
        }
    }
}
