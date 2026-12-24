//! Which schema a document needs, and what each schema may say.

use super::names::wide;
use super::{DocumentData, NamedGraph};
use crate::graph::{DataType, Kind, Literal, Pin};
use crate::semantic::{
    Act, Animation, Beat, Check, ClassSort, Content, Dispatch, Held, Purity, Receiver, Scope,
    Visibility,
};

/// Newest schema this build reads. Schema 2 adds the graph identity counter,
/// schema 3 adds declarations and typed literals, schema 4 adds nominal types,
/// collections, signals, classes and macros, schema 5 admits execution paths
/// that join at one input, schema 6 admits collections inside
/// collections, schema 7 addresses the object whose member a node uses, and
/// schema 8 states floats as `f64`, schema 9 says which nodes only a Debug
/// build runs, and schema 10 which members are not to be used any more, and
/// schema 11 the dialogue act that trades two items in one exchange, and
/// schema 12 state trees, and schema 13 what a state tree says beyond its first
/// form, or the identities of a query that its places do not tell, and schema 14
/// the dialogue branch and the condition that holds a tag, and schema 15 widget
/// trees and animation state machines, and what a breakpoint does beyond
/// stopping, and schema 16 the blend spaces, number parameters, layers and root
/// motion of a state machine, and schema 17 its notifies and curves and the
/// theme a widget gives a control.
/// Content is written in the oldest schema that can hold it.
pub const SCHEMA_VERSION: u32 = 17;
pub(super) const MARKS_SCHEMA: u32 = 17;
pub(super) const MOTION_SCHEMA: u32 = 16;
pub(super) const SCREEN_SCHEMA: u32 = 15;
pub(super) const BRANCH_SCHEMA: u32 = 14;
pub(super) const WIDER_STATES_SCHEMA: u32 = 13;
pub(super) const STATES_SCHEMA: u32 = 12;
pub(super) const TRADE_SCHEMA: u32 = 11;
const DEPRECATION_SCHEMA: u32 = 10;
const DEVELOPMENT_SCHEMA: u32 = 9;
const CURRENT_SCHEMA: u32 = 8;
const ADDRESSED_SCHEMA: u32 = 7;
const NESTED_SCHEMA: u32 = 6;
const JOINED_SCHEMA: u32 = 5;
const EXTENDED_SCHEMA: u32 = 4;
pub(super) const SEMANTIC_SCHEMA: u32 = 3;
const COUNTER_SCHEMA: u32 = 2;
pub(super) const IMPLIED_COUNTER_SCHEMA: u32 = 1;

/// What a document of one schema is allowed to say when it is read.
#[derive(Clone, Copy, Debug)]
pub(super) struct Dialect(pub(super) u32);

impl Dialect {
    /// Whether numbers are 64 bits wide and say so. An older document says
    /// `f32` and is read as what its author typed.
    pub(super) const fn doubles(self) -> bool {
        self.0 >= CURRENT_SCHEMA
    }

    /// Whether a node of a kind this version does not know is kept. An older
    /// schema is complete, so a word that is not in it is damage.
    pub(super) const fn keeps(self) -> bool {
        self.0 >= CURRENT_SCHEMA
    }

    /// Whether documents name the types, classes and members of the engine.
    pub(super) const fn engine(self) -> bool {
        self.0 >= CURRENT_SCHEMA
    }

    /// Whether content may be a state tree.
    pub(super) const fn states(self) -> bool {
        self.0 >= STATES_SCHEMA
    }

    /// Whether content may be a widget or a state machine of animations.
    pub(super) const fn screens(self) -> bool {
        self.0 >= SCREEN_SCHEMA
    }

    /// Whether a breakpoint may say more than that it stops.
    pub(super) const fn triggers(self) -> bool {
        self.0 >= SCREEN_SCHEMA
    }

    /// Whether a node may say that only a Debug build runs it.
    pub(super) const fn development(self) -> bool {
        self.0 >= DEVELOPMENT_SCHEMA
    }

    /// Whether a member may say that it is not to be used any more.
    pub(super) const fn deprecations(self) -> bool {
        self.0 >= DEPRECATION_SCHEMA
    }

    pub(super) const fn semantic(self) -> bool {
        self.0 >= SEMANTIC_SCHEMA
    }

    pub(super) const fn extended(self) -> bool {
        self.0 >= EXTENDED_SCHEMA
    }

    /// Whether nodes can be given the object whose member they use.
    pub(super) const fn addresses(self) -> bool {
        self.0 >= ADDRESSED_SCHEMA
    }

    /// Whether imports carry the members taken of their classes.
    pub(super) const fn interfaces(self) -> bool {
        self.0 >= NESTED_SCHEMA
    }

    /// How many collections one type of this schema holds inside one another.
    pub(super) const fn collections(self) -> usize {
        if self.0 >= NESTED_SCHEMA {
            crate::graph::MAX_COLLECTIONS
        } else {
            1
        }
    }
}

impl DocumentData {
    /// The schema this content is written in.
    pub fn schema(&self) -> u32 {
        if self.uses_marks() || self.themes_widgets() {
            MARKS_SCHEMA
        } else if self.uses_motions() {
            MOTION_SCHEMA
        } else if self.uses_screens() || self.uses_triggers() {
            SCREEN_SCHEMA
        } else if self.uses_branches() {
            BRANCH_SCHEMA
        } else if self.widens_states() {
            WIDER_STATES_SCHEMA
        } else if self.uses_states() {
            STATES_SCHEMA
        } else if self.uses_trade() {
            TRADE_SCHEMA
        } else if self.marks_deprecated() {
            DEPRECATION_SCHEMA
        } else if self.omits_in_release() {
            DEVELOPMENT_SCHEMA
        } else if self.is_current() {
            CURRENT_SCHEMA
        } else if self.addresses_instances() {
            ADDRESSED_SCHEMA
        } else if self.nests_collections()
            || self.takes_members()
            || self.declares_purity()
            || self.routes_by_type()
        {
            NESTED_SCHEMA
        } else if self.joins_paths() {
            JOINED_SCHEMA
        } else if self.is_extended() {
            EXTENDED_SCHEMA
        } else if self.is_semantic() {
            SEMANTIC_SCHEMA
        } else if implied_counter(&self.graphs) == Some(self.next_graph) {
            IMPLIED_COUNTER_SCHEMA
        } else {
            COUNTER_SCHEMA
        }
    }

    /// Whether a type or a value anywhere states what only the newest schema
    /// can.
    fn is_current(&self) -> bool {
        let newer = |ty: DataType| ty.mentions(DataType::Float) || ty.is_engine();
        let symbols = &self.symbols;
        let engine = !symbols.natives.is_empty()
            || !symbols.contents.is_empty()
            || !symbols.settings.is_default()
            || symbols
                .enumerations
                .iter()
                .any(|item| !item.source.is_here())
            || symbols.structures.iter().any(|item| !item.source.is_here())
            || symbols.macros.iter().any(|item| !item.source.is_here())
            || symbols.imports.iter().any(|item| item.symbol.is_none())
            || symbols.imports.iter().any(|item| !item.roots.is_empty())
            || symbols.variables.iter().any(|item| item.export.is_some())
            || symbols.functions.iter().any(|item| {
                item.receiver == Receiver::Static
                    || item.dispatch == Dispatch::Scripts
                    || item.purity == Purity::Waits
                    || item.remote.is_some()
            })
            || symbols.imports.iter().any(|item| {
                let mut members = item.members.iter();
                members.any(|member| member.receiver == Receiver::Static || member.remote)
            })
            || symbols
                .imports
                .iter()
                .any(|item| !item.implements.is_empty())
            || symbols
                .classes
                .iter()
                .any(|item| item.sort != ClassSort::Concrete)
            || symbols
                .classes
                .iter()
                .any(|item| !item.implements.is_empty())
            || symbols.classes.iter().any(|item| !item.defaults.is_empty());
        let typed = |kind: Kind| {
            let added = match kind {
                Kind::Select(ty) => !ty.is_primitive(),
                Kind::Collection(operation, _) => !operation.is_former(),
                Kind::Unknown(_)
                | Kind::Flow(_)
                | Kind::Compose(_)
                | Kind::Decompose(_)
                | Kind::Operate(..)
                | Kind::Same(_)
                | Kind::Refer(_)
                | Kind::Service(..)
                | Kind::Listen(_)
                | Kind::Gather(..)
                | Kind::Several(_)
                | Kind::Reference(_)
                | Kind::Send(..)
                | Kind::Row(_)
                | Kind::Rows(_)
                | Kind::Timeline(_)
                | Kind::Parent(_) => true,
                _ => false,
            };
            added || wide(kind) || kind.typed().is_some_and(newer)
        };
        engine
            || symbols.each_default().any(|held| held.has_type(&newer))
            || self.graphs.iter().any(|graph| {
                graph.data.nodes.iter().any(|node| {
                    let mut values = node.values();
                    !node.given.is_empty()
                        || typed(node.kind)
                        || values.any(|held| held.has_type(&newer))
                })
            })
    }

    /// Whether the document holds a state tree or a query.
    pub(super) fn uses_states(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| matches!(held.what, Held::StateTree(_) | Held::Query(_)))
    }

    /// Whether a state tree or a query says what its first form could not.
    pub(super) fn widens_states(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| match &held.what {
            Held::StateTree(tree) => tree.widened(),
            Held::Query(query) => query.renumbered(),
            _ => false,
        })
    }

    /// Whether the document holds a widget or a state machine of animations.
    fn uses_screens(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| matches!(held.what, Held::Widget(_) | Held::Animation(_)))
    }

    /// Whether it holds what a document of this schema could not say.
    pub(super) fn outgrows(&self, schema: u32) -> bool {
        (schema < MARKS_SCHEMA && (self.uses_marks() || self.themes_widgets()))
            || (schema < MOTION_SCHEMA && self.uses_motions())
            || (schema < SCREEN_SCHEMA && (self.uses_screens() || self.uses_triggers()))
            || (schema < BRANCH_SCHEMA && self.uses_branches())
            || (schema < WIDER_STATES_SCHEMA && self.widens_states())
            || (schema < TRADE_SCHEMA && self.uses_trade())
    }

    fn uses_triggers(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        let states = contents.any(|held| match &held.what {
            Held::StateTree(tree) => tree.states.iter().any(|state| state.trigger.is_some()),
            _ => false,
        });
        states
            || self.graphs.iter().any(|graph| {
                let mut nodes = graph.data.nodes.iter();
                nodes.any(|node| node.properties.breakpoint && node.trigger.is_some())
            })
    }

    /// Whether a state machine keys anything over its clips.
    fn uses_marks(&self) -> bool {
        let mut held = self.symbols.contents.iter().filter_map(Content::animation);
        held.any(|held| !held.notifies.is_empty() || !held.curves.is_empty())
    }

    /// Whether a widget gives one of its controls a theme.
    fn themes_widgets(&self) -> bool {
        let mut held = self.symbols.contents.iter().filter_map(Content::widget);
        held.any(|held| held.nodes.iter().any(|node| node.theme.is_some()))
    }

    /// Whether a state machine says more than clips, flags and one machine.
    fn uses_motions(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| held.animation().is_some_and(Animation::is_mixed))
    }

    /// Whether a dialogue branches, or asks whether a tag is held.
    fn uses_branches(&self) -> bool {
        let tag = |check| matches!(check, Check::Tag { .. });
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| match &held.what {
            Held::Dialogue(dialogue) => dialogue.beats.iter().any(|beat| match beat {
                Beat::Branch { .. } => true,
                Beat::Offer { options } => options
                    .iter()
                    .any(|offer| tag(offer.shown) || tag(offer.usable)),
                _ => false,
            }),
            _ => false,
        })
    }

    /// Whether a dialogue trades two items in one act.
    pub(super) fn uses_trade(&self) -> bool {
        self.symbols.contents.iter().any(|held| {
            matches!(&held.what, Held::Dialogue(dialogue) if dialogue.beats.iter().any(|beat| matches!(beat, Beat::Do { act: Act::Trade { .. }, .. })))
        })
    }

    fn marks_deprecated(&self) -> bool {
        let symbols = &self.symbols;
        let variables = symbols
            .variables
            .iter()
            .any(|item| item.deprecated.is_some());
        variables
            || symbols
                .functions
                .iter()
                .any(|item| item.deprecated.is_some())
    }

    fn omits_in_release(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut nodes = graph.data.nodes.iter();
            nodes.any(|node| node.properties.development)
        })
    }

    /// Whether a node is given the object whose member it uses.
    fn addresses_instances(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut edges = graph.data.edges.iter();
            edges.any(|edge| edge.to.1 == Pin::Target)
        })
    }

    fn declares_purity(&self) -> bool {
        let mut functions = self.symbols.functions.iter();
        functions.any(|function| function.purity != Purity::Impure)
    }

    fn routes_by_type(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let mut nodes = graph.data.nodes.iter();
            nodes.any(|node| matches!(node.kind, Kind::Relay(_)))
        })
    }

    /// Whether an import holds anything taken of its class.
    fn takes_members(&self) -> bool {
        let mut imports = self.symbols.imports.iter();
        imports.any(|item| !item.takes_nothing())
    }

    /// Whether a type or a value anywhere in the document holds a collection
    /// inside a collection.
    fn nests_collections(&self) -> bool {
        let typed = |kind: Kind| kind.typed().is_some_and(DataType::nests);
        self.symbols.each_default().any(Literal::nests)
            || self.graphs.iter().any(|graph| {
                graph
                    .data
                    .nodes
                    .iter()
                    .any(|node| typed(node.kind) || node.values().any(Literal::nests))
            })
    }

    /// Whether several connections arrive at one input. Only an execution
    /// input admits that.
    fn joins_paths(&self) -> bool {
        self.graphs.iter().any(|graph| {
            let edges = graph.data.edges.iter();
            let mut arrivals: Vec<_> = edges.map(|edge| edge.to).collect();
            arrivals.sort_unstable();
            let mut pairs = arrivals.windows(2);
            pairs.any(|pair| matches!(pair, [first, second] if first == second))
        })
    }

    fn is_extended(&self) -> bool {
        let symbols = &self.symbols;
        let declared = !(symbols.structures.is_empty()
            && symbols.enumerations.is_empty()
            && symbols.signals.is_empty()
            && symbols.classes.is_empty()
            && symbols.imports.is_empty()
            && symbols.macros.is_empty());
        let member = symbols.variables.iter().any(|variable| {
            matches!(variable.scope, Scope::Class(_)) || variable.visibility != Visibility::Public
        });
        let function = symbols.functions.iter().any(|function| {
            function.owner.is_some()
                || function.overrides.is_some()
                || function.visibility != Visibility::Public
        });
        let older = |kind: Kind| match kind {
            Kind::Literal(ty) => ty.is_primitive(),
            Kind::Merge | Kind::Relay(_) => false,
            Kind::Get(_) | Kind::Set(_) | Kind::Call(_) | Kind::Entry(_) | Kind::Return(_) => true,
            other => !other.is_resolved(),
        };
        declared
            || member
            || function
            || !symbols.each_default().all(Literal::is_scalar)
            || self
                .graphs
                .iter()
                .any(|graph| !graph.data.nodes.iter().all(|node| older(node.kind)))
    }

    fn is_semantic(&self) -> bool {
        let typed = |kind: Kind| !Kind::ALL.contains(&kind);
        self.next_symbol > 0
            || !self.symbols.is_empty()
            || self
                .graphs
                .iter()
                .any(|graph| graph.data.nodes.iter().any(|node| typed(node.kind)))
    }
}

/// The counter a schema 1 document implies. `None` once identities are exhausted.
fn implied_counter(graphs: &[NamedGraph]) -> Option<u32> {
    match graphs.iter().map(|graph| graph.id.number()).max() {
        Some(highest) => highest.checked_add(1),
        None => Some(0),
    }
}
