//! Trees compiled to Rust, bound to one game: the code is shared and static,
//! the tags are the game's, and an instance keeps only its pending tasks.

mod board;
mod observed;
mod value;

pub use board::Board;
pub use observed::Observed;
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
use gas_core::identity::{AttributeId, EntityId};
use gas_core::tags::{Match, TagId, TagTable};
use gas_core::world::{AbilityDefinition, ScopeSet, World};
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
    /// Activate the ability of this row on the actor in the variable at
    /// `target`, once, as an event of the tag of this row.
    Aim {
        ability: u32,
        event: u32,
        target: u16,
    },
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
}

/// What the rules of a compiled tree can ask of the game.
pub struct Facts<'a> {
    world: &'a World,
    owner: Option<EntityId>,
    tags: &'a [TagId],
    holdings: Option<&'a dyn Holdings>,
    board: Option<&'a Board>,
    observed: Observed,
    variables: &'static [(&'static str, Value)],
    derived: &'static [(u16, Derived)],
}

impl Facts<'_> {
    /// The number the variable at this place holds now; not a number when the
    /// game has nothing to read it from, which no rule or score takes.
    pub fn value(&self, at: usize) -> f64 {
        let mut read = self.derived.iter();
        if let Some((_, source)) = read.find(|held| usize::from(held.0) == at) {
            return self.read(at, *source);
        }
        let written = self.board.and_then(|board| board.value(at));
        let declared = self.variables.get(at).map(|held| held.1);
        match written.or(declared) {
            // An actor that is gone is not the same as none.
            Some(Value::Actor(Some(id))) if self.world.tags(id).is_none() => f64::NAN,
            held => held.map_or(0.0, Value::number),
        }
    }

    /// Whether the actor holds the tag at this place of the tree's tags.
    pub fn has(&self, tag: usize) -> bool {
        let held = self.owner.and_then(|owner| self.world.tags(owner));
        match (held, self.tags.get(tag)) {
            (Some(held), Some(tag)) => held.has(*tag, Match::Hierarchical),
            _ => false,
        }
    }

    /// How many of this item the actor holds; none without a bag.
    pub fn item_count(&self, key: u32) -> i64 {
        self.holdings.map_or(0, |held| held.item_count(key))
    }

    /// Where this quest of the actor stands; locked without a quest log.
    pub fn quest_state(&self, key: u32) -> u8 {
        self.holdings.map_or(0, |held| held.quest_state(key))
    }

    /// The value of this attribute of the actor; not a number when it has none.
    pub fn attribute(&self, key: u32) -> f64 {
        let number = u16::try_from(key).ok();
        let held = self.owner.and_then(|owner| self.world.attributes(owner));
        let value = held
            .zip(number)
            .and_then(|(held, number)| held.current(AttributeId::new(number)));
        value.map_or(f64::NAN, f64::from)
    }

    fn read(&self, at: usize, source: Derived) -> f64 {
        match source {
            Derived::Attribute(key) => self.attribute(key),
            Derived::Ratio(of, over) => {
                let ratio = self.attribute(of) / self.attribute(over);
                if ratio.is_finite() { ratio } else { f64::NAN }
            }
            Derived::Items(key) => {
                let held = self.holdings.filter(|held| held.counts_items());
                held.map_or(f64::NAN, |held| held.item_count(key) as f64)
            }
            Derived::Ready(_) => self.observed.value(at),
        }
    }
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
    /// The tags the actor holds while `state` is active, by place.
    fn held(&self, state: StateId) -> &'static [u16];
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
    /// Open the game tasks of `state`.
    fn enter(&self, state: StateId, board: &mut Board);
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board);
}

/// A tag a tree names that the game does not declare.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BindError {
    pub tag: &'static str,
}

impl fmt::Display for BindError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("the game does not declare a tag the tree names")
    }
}

impl Error for BindError {}

/// A tree bound to the game's tags. Cloning it shares what was resolved.
#[derive(Clone)]
pub struct Compiled {
    code: &'static dyn TreeCode,
    tags: Rc<[TagId]>,
    /// What each state holds, by state.
    scopes: Rc<[Option<ScopeSet>]>,
}

/// One entity's run of a bound tree.
pub type CompiledTree = Instance<Compiled, GasScope>;

impl Compiled {
    pub fn bind(code: &'static dyn TreeCode, table: &TagTable) -> Result<Self, BindError> {
        let mut tags = Vec::new();
        for name in code.tag_names() {
            tags.push(table.find(name).ok_or(BindError { tag: name })?);
        }
        let states = (0u16..).take(code.state_names().len());
        let scopes = states.map(|state| {
            let held = code.held(StateId(state));
            let found = held.iter().filter_map(|at| tags.get(usize::from(*at)));
            (!held.is_empty()).then(|| ScopeSet {
                tags: found.copied().collect(),
                effects: Vec::new(),
            })
        });
        Ok(Self {
            code,
            scopes: scopes.collect(),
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
            holdings: actor.holdings,
            observed: actor.observed,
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
