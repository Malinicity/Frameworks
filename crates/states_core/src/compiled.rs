//! Trees compiled to Rust, bound to one game: the code is shared and static,
//! the tags are the game's, and an instance keeps only its pending tasks.

mod asks;
mod board;
mod casts;
mod facts;
mod observed;
mod reads;
mod value;

pub use asks::TagAsks;
pub use board::Board;
pub use casts::{CastAt, Casts, Runs};
pub use facts::Facts;
pub use observed::Observed;
pub use reads::Reads;
pub use value::{MAX_VARIABLES, Value};

use crate::gas::{GasScope, GasTree, GasWorld};
use crate::instance::{Instance, Persist};
use crate::level::Level;
use crate::select::Selection;
use crate::tree::{Move, Priority, Tree};
use crate::{MAX_EVENTS, MAX_TASKS};
use core::error::Error;
use core::fmt;
use dialogue_core::Action;
use gas_core::effects::EffectDefinition;
use gas_core::identity::EntityId;
use gas_core::tags::{TagId, TagQuery, TagTable};
use gas_core::world::{AbilityDefinition, ScopeSet, World, holdable};
use snapshot::{Reader, SnapshotError, Writer};
use std::rc::Rc;

/// A state of a compiled tree, by its place in the tree.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StateId(pub u16);

/// An event of a compiled tree, by its place among the events it names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventId(pub u16);

/// The task that failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Failed {
    pub state: StateId,
    pub task: u8,
}

/// What a compiled tree acts on: the game's world, and the entity it acts for
/// when it has one.
pub struct Actor<'w> {
    pub gas: &'w mut World,
    pub owner: Option<EntityId>,
    /// The bag and the quest log of the entity, when it has them.
    pub holdings: Option<&'w dyn Holdings>,
    /// What the gate answered; the tree asks it before reading.
    pub observed: Observed,
}

/// What a tree can ask of the systems of its actor beyond the gameplay world.
pub trait Holdings {
    fn item_count(&self, key: u32) -> i64;
    /// The state number of a quest, as the quest log numbers them.
    fn quest_state(&self, key: u32) -> u8;
    /// Whether there is a bag to count in at all.
    fn counts_items(&self) -> bool {
        true
    }
    /// The ability this number names, when the game declares it.
    fn ability(&self, _key: u32) -> Option<Rc<AbilityDefinition>> {
        None
    }
    /// Where the actor is, when it has a body in the world; in a flat world the
    /// third number is zero.
    fn position(&self) -> Option<[f64; 3]> {
        None
    }
}

/// What a task of a tree asks of the game's other systems. The tree only says
/// it; the host does it and answers with `Board::complete_duty`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Duty {
    /// Once, as a beat of a dialogue does it.
    Act(Action),
    /// Run the dialogue of this name; the task ends with it.
    Talk(&'static str),
    /// Run the query of this name; the task succeeds when it finds a place, and
    /// writes the best one into this variable when it names one.
    Query(&'static str, Option<u16>),
    /// Run the query of this name again and again while the state is active,
    /// keeping what each look saw in these variables. The task never ends by
    /// itself.
    Watch(&'static str, Sight),
    /// Activate the ability of this row on the actor in the variable at
    /// `target`, once, as an event of the tag of this row. The task ends with
    /// the run: it succeeds when the run ends and fails when it is cancelled or
    /// refused; see `Casts`.
    Aim {
        ability: u32,
        event: u32,
        target: u16,
    },
}

/// The variables a watch keeps what it saw in, by place.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Sight {
    /// The best place, written only when one is found.
    pub into: Option<u16>,
    /// Whether the last look found a place.
    pub seen: Option<u16>,
    /// How far that place is; very large when none was found.
    pub distance: Option<u16>,
    /// Seconds since a look found one; very large before the first one does.
    pub unseen: Option<u16>,
}

impl GasWorld for Actor<'_> {
    fn gas(&mut self) -> Option<(&mut World, EntityId)> {
        let owner = self.owner?;
        Some((&mut *self.gas, owner))
    }
}

/// Where a variable the game is asked for comes from, by row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Derived {
    Attribute(u32),
    Ratio(u32, u32),
    Items(u32),
    /// Whether the actor could activate the ability of this row now.
    Ready(u32),
    /// How far the actor is from the place in the variable at this place.
    Distance(u16),
}

/// The code of one tree. The compiler writes it; it can be written by hand.
/// Names are listed in the order their numbers count.
pub trait TreeCode: Sync {
    fn name(&self) -> &'static str;
    /// Changes with anything that changes what a saved record means.
    fn hash(&self) -> u64;
    fn state_names(&self) -> &'static [&'static str];
    fn tag_names(&self) -> &'static [&'static str];
    fn event_names(&self) -> &'static [&'static str];
    fn task_names(&self) -> &'static [&'static str];
    /// The local values a run starts from, by name.
    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[]
    }
    /// The variables the game is asked for, by place: never written or saved.
    fn derived(&self) -> &'static [(u16, Derived)] {
        &[]
    }
    /// What the conditions on its states ask of the actor beyond the world; its
    /// variables say theirs in `derived`. It has no default: an unsaid read
    /// would be answered with zero where there is nothing to read it from.
    fn conditions_read(&self) -> Reads;
    /// The tags the actor holds while `state` is active, by place.
    fn held(&self, state: StateId) -> &'static [u16];
    /// The effects the actor holds while `state` is active, by name.
    fn held_effects(&self, _state: StateId) -> &'static [&'static str] {
        &[]
    }
    /// The conditions on tags that nest, by number.
    fn tag_queries(&self) -> &'static [TagAsks] {
        &[]
    }
    /// The whole path to `leaf`, root first.
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]>;
    fn start(
        &self,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>>;
    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>>;
    /// The first rule to follow at once after arriving.
    fn immediate(
        &self,
        _select: &mut Selection<'_, Compiled>,
        _facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        None
    }
    /// Task slots of `state`.
    fn tasks(&self, state: StateId) -> usize;
    /// What the task at this place of a state asks another system to do.
    fn duty(&self, _state: StateId, _task: u8) -> Option<Duty> {
        None
    }
    /// The numbers the game task at this place of a state is told with.
    fn task_numbers(&self, _state: StateId, _task: u8) -> &'static [f64] {
        &[]
    }
    /// Open the game tasks of `state`.
    fn enter(&self, state: StateId, board: &mut Board);
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board);
}

/// What a tree names that the game cannot give it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindError {
    /// A tag the game does not declare.
    Tag(&'static str),
    /// An effect the game does not declare.
    Effect(&'static str),
    /// An effect that does more than grant tags while it stays.
    Unsupported(&'static str),
    /// A condition names a tag past the ones the tree lists.
    Place,
}

impl fmt::Display for BindError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Tag(_) => "the game does not declare a tag the tree names",
            Self::Effect(_) => "the game does not declare an effect the tree names",
            Self::Unsupported(_) => "an effect of the tree does more than grant tags",
            Self::Place => "a condition of the tree names a tag it does not list",
        })
    }
}

impl Error for BindError {}

/// A tree bound to the game's tags. Cloning it shares what was resolved.
#[derive(Clone)]
pub struct Compiled {
    code: &'static dyn TreeCode,
    tags: Rc<[TagId]>,
    /// The nested conditions, by number.
    queries: Rc<[TagQuery]>,
    /// What each state holds, by state.
    scopes: Rc<[Option<ScopeSet>]>,
}

/// One entity's run of a bound tree.
pub type CompiledTree = Instance<Compiled, GasScope>;

impl Compiled {
    /// Bind a tree whose states hold no effects.
    pub fn bind(code: &'static dyn TreeCode, table: &TagTable) -> Result<Self, BindError> {
        Self::bind_with(code, table, &|_| None)
    }

    /// Bind a tree, finding the effects its states hold by name.
    pub fn bind_with(
        code: &'static dyn TreeCode,
        table: &TagTable,
        effect: &dyn Fn(&str) -> Option<Rc<EffectDefinition>>,
    ) -> Result<Self, BindError> {
        let mut tags = Vec::new();
        for name in code.tag_names() {
            tags.push(table.find(name).ok_or(BindError::Tag(name))?);
        }
        let mut scopes = Vec::new();
        for state in (0u16..).take(code.state_names().len()) {
            let held = code.held(StateId(state)).iter();
            let found = held.filter_map(|at| tags.get(usize::from(*at)).copied());
            let mut set = ScopeSet {
                tags: found.collect(),
                effects: Vec::new(),
            };
            for name in code.held_effects(StateId(state)) {
                let definition = effect(name).ok_or(BindError::Effect(name))?;
                if !holdable(&definition) {
                    return Err(BindError::Unsupported(name));
                }
                set.effects.push(definition);
            }
            let holds = !set.tags.is_empty() || !set.effects.is_empty();
            scopes.push(holds.then_some(set));
        }
        Ok(Self {
            code,
            queries: asks::queries(code.tag_queries(), &tags)?.into(),
            scopes: scopes.into(),
            tags: tags.into(),
        })
    }

    pub fn code(&self) -> &'static dyn TreeCode {
        self.code
    }

    /// The number the variable at `at` holds now for this actor.
    pub fn number(&self, at: usize, actor: &mut Actor<'_>, board: &Board) -> f64 {
        observed::observe(self.code.derived(), actor);
        self.facts(actor, Some(board)).value(at)
    }

    fn facts<'a>(&'a self, actor: &'a Actor<'_>, board: Option<&'a Board>) -> Facts<'a> {
        Facts {
            board,
            variables: self.code.variables(),
            derived: self.code.derived(),
            world: actor.gas,
            owner: actor.owner,
            tags: &self.tags,
            queries: &self.queries,
            holdings: actor.holdings,
            observed: actor.observed,
            starts: &[],
            under: None,
        }
    }
}

impl Tree for Compiled {
    type State = StateId;
    type Event = EventId;
    type Failure = Failed;
    type Memory = Board;
    type World<'w> = Actor<'w>;

    fn observe(&self, actor: &mut Actor<'_>) {
        observed::observe(self.code.derived(), actor);
    }

    fn start(&self, select: &mut Selection<'_, Self>, world: &Actor<'_>) -> Option<Move<StateId>> {
        self.code.start(select, &self.facts(world, None))
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Self>,
        board: &Board,
        world: &Actor<'_>,
    ) -> Option<Move<StateId>> {
        let facts = self.facts(world, Some(board));
        self.code.transition(priority, select, &facts)
    }

    fn immediate(
        &self,
        select: &mut Selection<'_, Self>,
        board: &Board,
        world: &Actor<'_>,
    ) -> Option<Move<StateId>> {
        let facts = self.facts(world, Some(board));
        self.code.immediate(select, &facts)
    }

    fn tasks(&self, state: StateId) -> usize {
        self.code.tasks(state)
    }

    fn enter(&self, state: StateId, board: &mut Board, _: &mut Actor<'_>) {
        self.code.enter(state, board);
    }

    fn exit(&self, state: StateId, board: &mut Board, _: &mut Actor<'_>) {
        board.close(state);
    }

    fn tick(
        &self,
        state: StateId,
        level: &mut Level<'_, Failed>,
        board: &mut Board,
        _: &mut Actor<'_>,
    ) {
        self.code.tick(state, level, board);
    }
}

impl GasTree for Compiled {
    fn scope(&self, state: StateId) -> Option<&ScopeSet> {
        self.scopes.get(usize::from(state.0))?.as_ref()
    }
}

/// A stable number for a name.
#[must_use]
pub fn identity_of(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Persist for Compiled {
    const EVENT_BYTES: usize = 2;
    const FAILURE_BYTES: usize = 3;
    const MEMORY_BYTES: usize = 1 + MAX_TASKS * board::BYTES + board::VALUE_BYTES;
    const LIMIT: usize = snapshot::HEADER
        + 32
        + crate::MAX_DEPTH * 12
        + MAX_TASKS * (2 + Self::FAILURE_BYTES)
        + Self::MEMORY_BYTES
        + MAX_EVENTS * Self::EVENT_BYTES;

    fn identity(&self) -> (u64, u64) {
        (identity_of(self.code.name()), self.code.hash())
    }

    fn state_id(&self, state: StateId) -> u16 {
        state.0
    }

    fn path(&self, leaf: u16) -> Option<&'static [StateId]> {
        self.code.path(StateId(leaf))
    }

    fn write_event(&self, event: EventId, out: &mut Writer) {
        out.u16(event.0);
    }

    fn read_event(&self, from: &mut Reader<'_>) -> Result<EventId, SnapshotError> {
        let event = from.u16()?;
        let known = usize::from(event) < self.code.event_names().len();
        known
            .then_some(EventId(event))
            .ok_or(SnapshotError::Invalid)
    }

    fn write_failure(&self, failed: Failed, out: &mut Writer) {
        out.u16(failed.state.0);
        out.u8(failed.task);
    }

    fn read_failure(&self, from: &mut Reader<'_>) -> Result<Failed, SnapshotError> {
        Ok(Failed {
            state: StateId(from.u16()?),
            task: from.u8()?,
        })
    }

    fn write_memory(&self, board: &Board, out: &mut Writer) {
        board.write(out);
    }

    fn read_memory(&self, from: &mut Reader<'_>) -> Result<Board, SnapshotError> {
        Board::read(
            from,
            self.code.state_names().len(),
            self.code.task_names().len(),
            self.code.variables(),
        )
    }
}
