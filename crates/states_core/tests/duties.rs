//! A tree that asks the other systems of its actor and has them do things: it
//! only says what it wants; the host answers and the tree goes on.

#![cfg(feature = "gas")]

use dialogue_core::Action;
use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use states_core::{
    Actor, Board, Compiled, CompiledTree, Duty, EventId, Facts, Failed, Finished, GasScope,
    Holdings, Instance, Level, Move, Priority, Reads, Selection, StateId, TreeCode,
};
use std::error::Error;

type Outcome = Result<(), Box<dyn Error>>;

const CLOSED: StateId = StateId(1);
const OPEN: StateId = StateId(2);
const AT_CLOSED: [StateId; 2] = [StateId(0), CLOSED];
const AT_OPEN: [StateId; 2] = [StateId(0), OPEN];
const KEY: u32 = 3;
const QUEST: u32 = 1;
const TAKE: Action = Action::TakeItem { key: KEY, count: 1 };

/// A chest that opens to whoever holds its key on its quest, takes the key
/// and has something said.
struct Chest;
static CHEST: Chest = Chest;

impl TreeCode for Chest {
    fn name(&self) -> &'static str {
        "Chest"
    }
    fn hash(&self) -> u64 {
        2
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Root", "Closed", "Open"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &["Try"]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn conditions_read(&self) -> Reads {
        Reads {
            items: true,
            quests: true,
        }
    }
    fn held(&self, _: StateId) -> &'static [u16] {
        &[]
    }
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf {
            CLOSED => Some(&AT_CLOSED),
            OPEN => Some(&AT_OPEN),
            _ => None,
        }
    }
    fn start(&self, select: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<Move<StateId>> {
        select.go(&AT_CLOSED, 0)
    }
    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        let may = facts.item_count(KEY) >= 1
            && facts.quest_state(QUEST) == 2
            // The actor has no such attribute, which is not the same as zero.
            && facts.attribute(1).is_nan();
        let tried = select.event() == Some(EventId(0));
        match select.leaf()? {
            CLOSED if priority == Priority::Normal && tried && may => {
                select.go(&AT_OPEN, 1).map(Move::by_event)
            }
            _ => None,
        }
    }
    fn tasks(&self, state: StateId) -> usize {
        if state == OPEN { 2 } else { 0 }
    }
    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state, task) {
            (OPEN, 0) => Some(Duty::Act(TAKE)),
            (OPEN, 1) => Some(Duty::Talk("Greeting")),
            _ => None,
        }
    }
    fn enter(&self, state: StateId, board: &mut Board) {
        if state == OPEN {
            board.open_duty(OPEN, 0);
            board.open_duty(OPEN, 1);
        }
    }
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state == OPEN {
            let (taken, said) = (board.status(OPEN, 0), board.status(OPEN, 1));
            level.required(0, || taken);
            level.required(1, || said);
        }
    }
}

struct Pocket;

impl Holdings for Pocket {
    fn item_count(&self, key: u32) -> i64 {
        i64::from(key == KEY)
    }
    fn quest_state(&self, key: u32) -> u8 {
        if key == QUEST { 2 } else { 0 }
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
}

impl Rig {
    fn new() -> Result<Self, Box<dyn Error>> {
        let table = TagTable::build(&TagDeclarations::default()).map_err(|_| "the table")?;
        let mut world = World::new(WorldConfig {
            limits: Limits::default(),
            table,
            random: Box::new(Quiet),
        })
        .map_err(|_| "the world")?;
        let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
        Ok(Self { world, owner })
    }

    fn actor<'a>(&'a mut self, holdings: Option<&'a dyn Holdings>) -> Actor<'a> {
        Actor {
            gas: &mut self.world,
            owner: Some(self.owner),
            holdings,
            observed: Default::default(),
        }
    }
}

fn chest() -> Result<CompiledTree, Box<dyn Error>> {
    let table = TagTable::build(&TagDeclarations::default()).map_err(|_| "the table")?;
    let bound = Compiled::bind(&CHEST, &table)?;
    Ok(Instance::with_scope(
        bound,
        Board::default(),
        0,
        GasScope::default(),
    ))
}

#[test]
fn a_tree_asks_what_is_held_and_waits_for_what_it_asked_to_be_done() -> Outcome {
    let mut rig = Rig::new()?;
    let mut chest = chest()?;
    chest.start(&mut rig.actor(None))?;
    chest.post(EventId(0))?;
    let report = chest.tick(0.1, &mut rig.actor(None))?;
    assert_eq!(report.unhandled, Some(EventId(0)), "nothing is held");

    chest.post(EventId(0))?;
    chest.tick(0.1, &mut rig.actor(Some(&Pocket)))?;
    assert_eq!(chest.active(), AT_OPEN);
    let asked: Vec<_> = chest.memory_mut().news().collect();
    assert_eq!(asked, [(OPEN, 0, None), (OPEN, 1, None)]);

    // A save keeps what is still owed, and a restore asks for none of it again.
    let record = chest.save()?;
    let mut back = self::chest()?;
    back.restore(&record, &mut rig.actor(None))?;
    assert_eq!(back.memory_mut().news().count(), 0);
    let owed: Vec<_> = back.memory().pending().collect();
    assert_eq!(owed, [(OPEN, 0, None), (OPEN, 1, None)]);

    // Only its host answers what a tree asked to be done.
    assert!(!back.memory_mut().complete(0, true));
    assert!(back.memory_mut().complete_duty(OPEN, 0, true));
    assert!(!back.memory_mut().complete_duty(OPEN, 0, true));
    back.tick(0.1, &mut rig.actor(None))?;
    assert_eq!(back.active(), AT_OPEN, "the dialogue still runs");
    assert!(back.memory_mut().complete_duty(OPEN, 1, false));
    back.tick(0.1, &mut rig.actor(None))?;
    let report = back.tick(0.1, &mut rig.actor(None))?;
    let why = Failed {
        state: OPEN,
        task: 1,
    };
    assert_eq!(
        report.finished,
        Some(Finished::Failed(why)),
        "no rule took it"
    );
    Ok(())
}
