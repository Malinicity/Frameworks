//! What a document holds as data: tables of rows, timelines of keys,
//! dialogues, state trees, queries, widget trees and animation state machines.
//!
//! None is taken from another document: what one of them gives crosses as
//! the result of a function.

mod animation;
mod dialogue;
mod query;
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
pub use animation::{Comparison, StateAlias, transition_sources};
pub use widget::{
    Area, Areas, Edges, Extent, Focus, FocusMode, Grip, MAX_WIDGET_DEPTH, MAX_WIDGET_NODES,
    MouseFilter, SizeFlags, Sizing, TextureFile, ThemeFile, ValueRange, Widget, WidgetClass,
    WidgetEdit, WidgetError, WidgetFault, WidgetGesture, WidgetNode, WidgetProperty, WidgetSide,
    WidgetSignal,
};

pub use dialogue::{
    ACTS, Act, Answer, Beat, CHECKS, Check, Dialogue, Field, MAX_ASKED, MAX_BEATS, MAX_LINE,
    MAX_OFFERS, MAX_QUEUED_ACTIONS, Offer, Part, STATES, Then,
};
pub use query::{
    CURVES, FROM, GENERATORS, MAX_QUERY_POINTS, MAX_QUERY_TESTS, MEASURES, Measure, PICKS, Query,
    QueryCurve, QueryField, QueryGenerator, QueryPick, QueryTest, SPACES, TestPart,
};
pub use sheet::{CellError, CellFault};
pub use timeline::{
    Clock, Curve, Key, Lanes, MAX_KEYS, MAX_LANES, MAX_TRACKS, Timeline, Track, TrackSort,
};
pub use tree::{
    ActPart, AskPart, MAX_PATH_TASKS, MAX_STATE_RULES, MAX_STATE_TAGS, MAX_STATE_TASKS, MAX_STATES,
    MAX_TREE_DEPTH, MAX_TREE_VARIABLES, PICKS_OF_CHILD, PRIORITIES, REMOVED, RulePriority, SCORES,
    StateTree, TAG_ASKS, TagAsk, TreeField, TreeLink, TreeNeed, TreePick, TreeRule, TreeScore,
    TreeState, TreeTask, TreeUse, TreeValue, TreeVariable, TreeWhen, VARIABLE_KINDS, VariablePart,
    WHENS, Weight,
};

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
            Self::Identity => "The tracks or keys are not in their written order.",
            Self::TooManyBeats => "A dialogue holds at most 512 beats.",
            Self::Beat => {
                "A beat says something up to 512 characters, goes to a beat that exists and asks for something that can be."
            }
            Self::Offers => "A beat offers between one and sixteen answers.",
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

    /// The structure of its rows, or the class it belongs to. A dialogue names none.
    pub const fn refers(&self) -> Option<SymbolId> {
        match &self.what {
            Held::Table(table) => Some(table.of),
            Held::Timeline(timeline) => Some(timeline.owner),
            Held::Dialogue(_)
            | Held::StateTree(_)
            | Held::Query(_)
            | Held::Widget(_)
            | Held::Animation(_) => None,
        }
    }

    /// Whether it names this declaration: its structure or class, a dialogue
    /// it calls or runs, a function a control calls, or a widget it holds.
    pub fn mentions(&self, symbol: SymbolId) -> bool {
        self.refers() == Some(symbol)
            || self.dialogue().is_some_and(|held| held.calls(symbol))
            || self.state_tree().is_some_and(|held| held.names(symbol))
            || self.widget().is_some_and(|held| {
                let held_widgets = held.instances().map(|(_, used)| used);
                held.functions()
                    .chain(held_widgets)
                    .any(|used| used == symbol)
            })
            || self
                .animation()
                .is_some_and(|held| held.class == Some(symbol))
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
