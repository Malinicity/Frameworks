//! A tree that keeps its actor near a place: how far the actor is from it is
//! read from the game whenever a rule asks.

#![cfg(feature = "gas")]

use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use states_core::{
    Actor, Board, Compiled, CompiledTree, Derived, Facts, Failed, GasScope, Holdings, Instance,
    Level, Move, Priority, Reads, Selection, StateId, TreeCode, Value,
};
use std::error::Error;

type Outcome = Result<(), Box<dyn Error>>;

const NEAR: StateId = StateId(1);
const FAR: StateId = StateId(2);
const AT_NEAR: [StateId; 2] = [StateId(0), NEAR];
const AT_FAR: [StateId; 2] = [StateId(0), FAR];
const HOME: usize = 0;
const AWAY: usize = 1;
const LEASH: f64 = 10.0;

struct Tether;
static TETHER: Tether = Tether;

impl TreeCode for Tether {
    fn name(&self) -> &'static str {
        "Tether"
    }
    fn hash(&self) -> u64 {
        3
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Root", "Near", "Far"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[
            ("Home", Value::Place([0.0; 3])),
            ("Away", Value::Number(0.0)),
        ]
    }
    fn derived(&self) -> &'static [(u16, Derived)] {
        &[(1, Derived::Distance(0))]
    }
    fn conditions_read(&self) -> Reads {
        Reads::default()
    }
    fn held(&self, _: StateId) -> &'static [u16] {
        &[]
    }
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf {
            NEAR => Some(&AT_NEAR),
            FAR => Some(&AT_FAR),
            _ => None,
        }
    }
    fn start(&self, select: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<Move<StateId>> {
        select.go(&AT_NEAR, 0)
    }
    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        let away = facts.value(AWAY);
        match select.leaf()? {
            NEAR if priority == Priority::Normal && away > LEASH => select.go(&AT_FAR, 1),
            FAR if priority == Priority::Normal && away <= LEASH => select.go(&AT_NEAR, 1),
            _ => None,
        }
    }
    fn tasks(&self, _: StateId) -> usize {
        0
    }
    fn enter(&self, _: StateId, _: &mut Board) {}
    fn tick(&self, _: StateId, _: &mut Level<'_, Failed>, _: &mut Board) {}
}

/// A body at a place, or an actor with none.
struct Body(Option<[f64; 3]>);

impl Holdings for Body {
    fn item_count(&self, _: u32) -> i64 {
        0
    }
    fn quest_state(&self, _: u32) -> u8 {
        0
    }
    fn position(&self) -> Option<[f64; 3]> {
        self.0
    }
}

struct Quiet;

impl RandomSource for Quiet {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

struct Rig {
    world: World,
    owner: EntityId,
    tree: CompiledTree,
}

impl Rig {
    fn new() -> Result<Self, Box<dyn Error>> {
        let table = TagTable::build(&TagDeclarations::default()).map_err(|_| "the table")?;
        let bound = Compiled::bind(&TETHER, &table)?;
        let mut world = World::new(WorldConfig {
            limits: Limits::default(),
            table,
            random: Box::new(Quiet),
        })
        .map_err(|_| "the world")?;
        let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
        let tree = Instance::with_scope(bound, Board::default(), 0, GasScope::default());
        Ok(Self { world, owner, tree })
    }

    /// Tick with the body at `at`, and how far the tree says it is after it.
    fn tick(&mut self, at: Option<[f64; 3]>) -> Result<(StateId, f64), Box<dyn Error>> {
        let body = Body(at);
        let mut actor = Actor {
            gas: &mut self.world,
            owner: Some(self.owner),
            holdings: Some(&body),
            observed: Default::default(),
        };
        if !self.tree.is_running() {
            self.tree.start(&mut actor)?;
        }
        self.tree.tick(0.1, &mut actor)?;
        let away = self
            .tree
            .tree()
            .number(AWAY, &mut actor, self.tree.memory());
        let leaf = *self.tree.active().last().ok_or("no state is active")?;
        Ok((leaf, away))
    }
}

#[test]
fn a_tree_reads_how_far_its_actor_is_from_a_place() -> Outcome {
    let mut rig = Rig::new()?;
    // Nothing wrote the place yet, so there is nothing to be far from.
    let (leaf, away) = rig.tick(Some([50.0, 0.0, 0.0]))?;
    assert!(away.is_nan(), "{away}");
    assert_eq!(leaf, NEAR);
    assert!(
        rig.tree
            .memory_mut()
            .put(HOME, Value::Place([2.0, 0.0, 0.0]))
    );
    let (leaf, away) = rig.tick(Some([5.0, 4.0, 0.0]))?;
    assert!((away - 5.0).abs() < 1e-9, "{away}");
    assert_eq!(leaf, NEAR);
    let (leaf, away) = rig.tick(Some([2.0, 0.0, 30.0]))?;
    assert!((away - 30.0).abs() < 1e-9, "{away}");
    assert_eq!(leaf, FAR);
    // With no body there is no distance, which no rule takes.
    let (leaf, away) = rig.tick(None)?;
    assert!(away.is_nan(), "{away}");
    assert_eq!(leaf, FAR);
    let (leaf, _) = rig.tick(Some([2.0, 0.0, 1.0]))?;
    assert_eq!(leaf, NEAR);
    Ok(())
}
