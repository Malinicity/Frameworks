//! A tree asks whether its actor could activate an ability now, through the
//! activation gate itself: asking changes nothing and authorizes nothing.

#![cfg(feature = "gas")]

use gas_core::identity::EntityId;
use gas_core::tags::{Operator, TagDeclarations, TagQuery, TagQueryExpression, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, EntitySetup, Flow, GrantOptions, Limits, World,
    WorldConfig,
};
use states_core::{
    Actor, Board, Compiled, CompiledTree, Derived, Facts, Failed, GasScope, Holdings, Instance,
    Level, Move, Priority, Reads, Selection, StateId, TreeCode, Value,
};
use std::error::Error;
use std::rc::Rc;

type Outcome = Result<(), Box<dyn Error>>;

const ROOT: StateId = StateId(0);
const IDLE: StateId = StateId(1);
const CAST: StateId = StateId(2);
const SPENT: StateId = StateId(3);
const AT_IDLE: [StateId; 2] = [ROOT, IDLE];
const AT_CAST: [StateId; 2] = [ROOT, CAST];
const AT_SPENT: [StateId; 2] = [ROOT, SPENT];
/// The key of the ability the tree asks about.
const BOLT: u32 = 3;

/// Casts when it can, and leaves at once when casting is no longer possible.
struct Caster;
static CASTER: Caster = Caster;

impl TreeCode for Caster {
    fn name(&self) -> &'static str {
        "Caster"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Root", "Idle", "Cast", "Spent"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &["State.Busy"]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("bolt", Value::Flag(false))]
    }
    fn derived(&self) -> &'static [(u16, Derived)] {
        &[(0, Derived::Ready(BOLT))]
    }
    fn conditions_read(&self) -> Reads {
        Reads::default()
    }
    fn held(&self, state: StateId) -> &'static [u16] {
        match state {
            CAST => &[0],
            _ => &[],
        }
    }
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf {
            IDLE => Some(&AT_IDLE),
            CAST => Some(&AT_CAST),
            SPENT => Some(&AT_SPENT),
            _ => None,
        }
    }
    fn start(
        &self,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        let to = if facts.value(0) >= 1.0 {
            &AT_CAST
        } else {
            &AT_IDLE
        };
        select.go(to, 0)
    }
    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        if priority != Priority::Normal
            || select.leaf()? != IDLE
            || facts.value(0).is_nan()
            || facts.value(0) < 1.0
        {
            return None;
        }
        select.go(&AT_CAST, 1)
    }
    fn immediate(
        &self,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        if select.leaf()? != CAST || facts.value(0) != 0.0 {
            return None;
        }
        select.go(&AT_SPENT, 1)
    }
    fn tasks(&self, _: StateId) -> usize {
        0
    }
    fn enter(&self, _: StateId, _: &mut Board) {}
    fn tick(&self, _: StateId, _: &mut Level<'_, Failed>, _: &mut Board) {}
}

struct Idle;

impl Ability for Idle {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

struct Spells(Rc<AbilityDefinition>);

impl Holdings for Spells {
    fn item_count(&self, _: u32) -> i64 {
        0
    }
    fn quest_state(&self, _: u32) -> u8 {
        0
    }
    fn ability(&self, key: u32) -> Option<Rc<AbilityDefinition>> {
        (key == BOLT).then(|| Rc::clone(&self.0))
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
    table: TagTable,
    spells: Spells,
}

fn declared() -> Result<TagTable, Box<dyn Error>> {
    let mut names = TagDeclarations::default();
    for name in ["State.Busy", "State.Silenced"] {
        names.add(name).map_err(|_| "a tag")?;
    }
    Ok(TagTable::build(&names).map_err(|_| "the table")?)
}

/// A bolt nobody can cast while silenced or busy.
fn rig() -> Result<Rig, Box<dyn Error>> {
    let table = declared()?;
    let mut bolt = AbilityDefinition::new(Rc::new(|| Some(Box::new(Idle) as Box<dyn Ability>)));
    let blocked = ["State.Silenced", "State.Busy"].map(|name| table.find(name));
    bolt.activation_blocked = TagQuery::new(TagQueryExpression {
        operator: Operator::AnyOf,
        tags: blocked.into_iter().flatten().collect(),
        expressions: Vec::new(),
    });
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: declared()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    Ok(Rig {
        world,
        owner,
        table,
        spells: Spells(Rc::new(bolt)),
    })
}

impl Rig {
    fn caster(&self) -> Result<CompiledTree, Box<dyn Error>> {
        let bound = Compiled::bind(&CASTER, &self.table)?;
        Ok(Instance::with_scope(
            bound,
            Board::default(),
            0,
            GasScope::default(),
        ))
    }

    fn actor(&mut self) -> Actor<'_> {
        Actor {
            gas: &mut self.world,
            owner: Some(self.owner),
            holdings: Some(&self.spells),
            observed: states_core::Observed::default(),
        }
    }

    fn learn(&mut self) -> Outcome {
        let definition = Rc::clone(&self.spells.0);
        self.world
            .grant(self.owner, &definition, GrantOptions::default())
            .map_err(|_| "a grant")?;
        Ok(())
    }

    fn silence(&mut self, silenced: bool) -> Outcome {
        let tag = self.table.find("State.Silenced").ok_or("no tag")?;
        if silenced {
            self.world.add_tag(self.owner, tag);
        } else {
            self.world.remove_tag(self.owner, tag);
        }
        Ok(())
    }
}

#[test]
fn a_rule_follows_what_the_activation_gate_answers_now() -> Outcome {
    let mut rig = rig()?;
    let mut tree = rig.caster()?;
    tree.start(&mut rig.actor())?;
    assert_eq!(tree.active(), AT_IDLE);
    tree.tick(0.1, &mut rig.actor())?;
    assert_eq!(tree.active(), AT_IDLE, "no grant: nothing to ask about");

    rig.learn()?;
    rig.silence(true)?;
    tree.tick(0.1, &mut rig.actor())?;
    assert_eq!(tree.active(), AT_IDLE, "the gate refuses a silenced actor");

    rig.silence(false)?;
    tree.tick(0.1, &mut rig.actor())?;
    // Casting makes the actor busy, so the gate is asked again on arrival.
    assert_eq!(tree.active(), AT_SPENT);
    Ok(())
}

#[test]
fn the_first_path_can_ask_the_gate_too() -> Outcome {
    let mut rig = rig()?;
    rig.learn()?;
    let mut tree = rig.caster()?;
    tree.start(&mut rig.actor())?;
    assert_eq!(
        tree.active(),
        AT_SPENT,
        "ready at the start, busy on arrival"
    );
    Ok(())
}
