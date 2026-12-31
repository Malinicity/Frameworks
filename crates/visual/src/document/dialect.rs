//! Which schema a document needs, and what each schema may say.

use super::{DocumentData, NamedGraph};
use crate::graph::{AbilityNode, Kind, Pin, Service};
use crate::semantic::{Content, Held};
use std::sync::Arc;

mod current;
mod earlier;
mod machines;
mod screens;
mod talk;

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
/// theme, clipping, tooltip and input handling a widget gives a control, and the
/// controls that are instances of other widgets, and schema 18 the state aliases
/// and number comparisons of a state machine, and schema 19 the numbers a
/// conversation keeps for itself, the grid, smoothing and sync of a blend space,
/// the sync and bone branches of a layer, and the effects and nested tag groups
/// of a state, and schema 20 the controls a widget was given after its first
/// nine and what only they say, and the graphs of abilities, and schema 21 several
/// conditions on one answer or branch of a dialogue, and schema 22 more than 64
/// graphs and connections between a weak reference and the object it names, and
/// schema 23 numbers of queries and trees read from table cells and several
/// compared conditions of a state, and schema 24 query tasks that ask again
/// and conditions that compare two variables, and schema 25 variables that say
/// how far a place is, and schema 26 where a control draws its text, and
/// schema 27 optional states of a machine and blend points placed by parameters,
/// and schema 28 widgets that follow an actor, and schema 29 structure fields
/// that name the rows of a table, enumerations of more than 64 cases and the
/// Previous input of Load.
/// Content is written in the oldest schema that can hold it.
pub const SCHEMA_VERSION: u32 = 29;
pub(super) const LINKED_SCHEMA: u32 = 29;
pub(super) const FOLLOWED_SCHEMA: u32 = 28;
pub(super) const RUNTIME_SCHEMA: u32 = 27;
pub(super) const ALIGNED_SCHEMA: u32 = 26;
pub(super) const DISTANCE_SCHEMA: u32 = 25;
pub(super) const SENSING_SCHEMA: u32 = 24;
pub(super) const BOUND_SCHEMA: u32 = 23;
pub(super) const ROOMY_SCHEMA: u32 = 22;
pub(super) const CONDITIONS_SCHEMA: u32 = 21;
/// How many graphs a document of a schema before [`ROOMY_SCHEMA`] holds.
const EARLIER_GRAPHS: usize = 64;
/// How many cases an enumeration of a schema before [`LINKED_SCHEMA`] holds.
const EARLIER_CASES: usize = 64;
pub(super) const CONTROLS_SCHEMA: u32 = 20;
pub(super) const TUNING_SCHEMA: u32 = 19;
pub(super) const RULES_SCHEMA: u32 = 18;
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

    /// Whether a number may be read from a table cell, and a state compare.
    pub(super) const fn binds(self) -> bool {
        self.0 >= BOUND_SCHEMA
    }

    /// Whether a query may ask again, and a condition compare two variables.
    pub(super) const fn senses(self) -> bool {
        self.0 >= SENSING_SCHEMA
    }

    /// Whether a variable may say how far a place is.
    pub(super) const fn measures(self) -> bool {
        self.0 >= DISTANCE_SCHEMA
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

    /// Whether a class may be the graph of an ability.
    pub(super) const fn abilities(self) -> bool {
        self.0 >= CONTROLS_SCHEMA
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

    /// Whether a structure can say whose rows its fields name.
    pub(super) const fn links_rows(self) -> bool {
        self.0 >= LINKED_SCHEMA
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
        let trees = || {
            self.symbols
                .contents
                .iter()
                .filter_map(|held| held.state_tree())
        };
        if self.needs_newest() {
            LINKED_SCHEMA
        } else if self.follows_actors() || self.reads_owner_rows() {
            FOLLOWED_SCHEMA
        } else if self.tunes_runtime() {
            RUNTIME_SCHEMA
        } else if self.aligns_text() {
            ALIGNED_SCHEMA
        } else if trees().any(|tree| tree.measures()) {
            DISTANCE_SCHEMA
        } else if trees().any(|tree| tree.senses()) {
            SENSING_SCHEMA
        } else if self.binds_cells() {
            BOUND_SCHEMA
        } else if self.needs_room() {
            ROOMY_SCHEMA
        } else if self.gathers_conditions() {
            CONDITIONS_SCHEMA
        } else if self.says_what_is_newest() {
            CONTROLS_SCHEMA
        } else if self.tunes() {
            TUNING_SCHEMA
        } else if self.uses_rules() {
            RULES_SCHEMA
        } else if self.uses_marks() || self.dresses_widgets() {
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

    /// Whether it says something only [`LINKED_SCHEMA`] and later can hold.
    fn needs_newest(&self) -> bool {
        self.links_fields() || self.holds_many_cases() || self.reads_replaced_saves()
    }

    /// Whether a structure says whose rows a field names.
    fn links_fields(&self) -> bool {
        let mut structures = self.symbols.structures.iter();
        structures.any(|item| !item.row_links.is_empty())
    }

    /// Whether an enumeration of the document holds more cases than an earlier
    /// reader admits. One taken from the engine had room already.
    fn holds_many_cases(&self) -> bool {
        let mut enumerations = self.symbols.enumerations.iter();
        enumerations.any(|item| !item.source.is_engine() && item.cases.len() > EARLIER_CASES)
    }

    /// Whether a Load node says which copy of its save it reads, by its second
    /// input, which earlier readers do not have.
    fn reads_replaced_saves(&self) -> bool {
        let previous = Pin::Slot(1);
        self.graphs.iter().any(|graph| {
            graph.data.nodes.iter().any(|node| {
                matches!(node.kind, Kind::Service(Service::Restore, _))
                    && (node.given.get(previous).is_some()
                        || graph
                            .data
                            .edges
                            .iter()
                            .any(|edge| edge.to == (node.id, previous)))
            })
        })
    }

    /// Whether a query or a tree reads a table cell or compares a value.
    fn binds_cells(&self) -> bool {
        self.symbols.contents.iter().any(|held| match &held.what {
            Held::Query(query) => !query.bound.is_empty(),
            Held::StateTree(tree) => tree.binds_cells(),
            _ => false,
        })
    }

    /// Whether it holds more graphs, or connects weak references in a way, an
    /// earlier schema does not admit.
    fn needs_room(&self) -> bool {
        if self.graphs.len() > EARLIER_GRAPHS {
            return true;
        }
        let name_of = |id| {
            let graph = self.graphs.iter().find(|graph| graph.id == id);
            graph.map(|graph| &*graph.name)
        };
        let nominals = self.symbols.nominals();
        let apart = Arc::new(nominals.keeping_weak_apart());
        self.graphs.iter().any(|graph| {
            let resolve = |kind| self.symbols.contract(kind, name_of);
            graph.data.admit_with(resolve, &apart).is_err()
                && graph.data.admit_with(resolve, &nominals).is_ok()
        })
    }

    /// Whether it holds what only schema 20 and later say first.
    fn says_what_is_newest(&self) -> bool {
        self.uses_later_controls()
            || self.borrows_tables()
            || self.clocks_machines()
            || self.uses_abilities()
            || self.uses_later_talk()
            || self.names_rows()
    }

    /// Whether an ability graph asks for the row of its owner.
    fn reads_owner_rows(&self) -> bool {
        let mut nodes = self.graphs.iter().flat_map(|graph| &graph.data.nodes);
        let asked = Service::Ability(AbilityNode::OwnerRow);
        nodes.any(|node| matches!(node.kind, Kind::Service(service, _) if service == asked))
    }

    /// Whether it holds the graph of an ability or a node only one has.
    fn uses_abilities(&self) -> bool {
        let mut nodes = self.graphs.iter().flat_map(|graph| &graph.data.nodes);
        self.symbols.classes.iter().any(|class| class.ability)
            || nodes.any(|node| matches!(node.kind, Kind::Service(Service::Ability(_), _)))
    }

    /// Whether it reads a table of another document.
    fn borrows_tables(&self) -> bool {
        let mut tables = self.symbols.contents.iter().filter_map(Content::table);
        tables.any(|table| !table.source.is_here())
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

    /// Whether it says what only the newest schema can.
    fn tunes(&self) -> bool {
        let holds = self.symbols.contents.iter().any(|held| match &held.what {
            Held::StateTree(tree) => {
                let mut states = tree.states.iter();
                states.any(|state| !state.groups.is_empty() || !state.effects.is_empty())
            }
            _ => false,
        });
        holds || self.uses_numbers() || self.tunes_motions()
    }

    /// Whether it holds what a document of this schema could not say.
    pub(super) fn outgrows(&self, schema: u32) -> bool {
        // A weak connection is refused where the connections are admitted.
        (schema < ROOMY_SCHEMA && self.graphs.len() > EARLIER_GRAPHS)
            || (schema < LINKED_SCHEMA && self.needs_newest())
            || (schema < FOLLOWED_SCHEMA && (self.follows_actors() || self.reads_owner_rows()))
            || (schema < RUNTIME_SCHEMA && self.tunes_runtime())
            || (schema < ALIGNED_SCHEMA && self.aligns_text())
            || (schema < CONDITIONS_SCHEMA && self.gathers_conditions())
            || (schema < CONTROLS_SCHEMA && self.says_what_is_newest())
            || (schema < TUNING_SCHEMA && self.tunes())
            || (schema < RULES_SCHEMA && self.uses_rules())
            || (schema < MARKS_SCHEMA && (self.uses_marks() || self.dresses_widgets()))
            || (schema < MOTION_SCHEMA && self.uses_motions())
            || (schema < SCREEN_SCHEMA && (self.uses_screens() || self.uses_triggers()))
            || (schema < BRANCH_SCHEMA && self.uses_branches())
            || (schema < WIDER_STATES_SCHEMA && self.widens_states())
            || (schema < TRADE_SCHEMA && self.uses_trade())
    }
}

/// The counter a schema 1 document implies. `None` once identities are exhausted.
fn implied_counter(graphs: &[NamedGraph]) -> Option<u32> {
    match graphs.iter().map(|graph| graph.id.number()).max() {
        Some(highest) => highest.checked_add(1),
        None => Some(0),
    }
}
