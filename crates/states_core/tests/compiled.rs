//! A tree bound to a game: its code is shared and static, its tags are the
//! game's, and only its pending tasks are its own.

#![cfg(feature = "gas")]

use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use states_core::{
    Actor, BindError, Board, Compiled, CompiledTree, EventId, Facts, Failed, GasScope, Instance,
    Level, Move, Priority, Reads, RestoreError, Selection, StateId, Status, TreeCode,
};
use std::error::Error;

type Outcome = Result<(), Box<dyn Error>>;

const ROOT: StateId = StateId(0);
const OFF: StateId = StateId(1);
const ON: StateId = StateId(2);
const AT_OFF: [StateId; 2] = [ROOT, OFF];
const AT_ON: [StateId; 2] = [ROOT, ON];

/// A lever: pulled on with a key, it lights until the game says so.
struct Lever;
static LEVER: Lever = Lever;

impl TreeCode for Lever {
    fn name(&self) -> &'static str {
        "Lever"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Root", "Off", "On"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &["Has.Key", "State.Open"]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &["Pull"]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &["Light"]
    }
    fn conditions_read(&self) -> Reads {
        Reads::default()
    }
    fn held(&self, state: StateId) -> &'static [u16] {
        match state {
            ON => &[1],
            _ => &[],
        }
    }
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf {
            OFF => Some(&AT_OFF),
            ON => Some(&AT_ON),
            _ => None,
        }
    }
    fn start(&self, select: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<Move<StateId>> {
        select.go(&AT_OFF, 0)
    }
    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        if priority != Priority::Normal {
            return None;
        }
        let pulled = select.event() == Some(EventId(0));
        match select.leaf()? {
            OFF if pulled && facts.has(0) => select.go(&AT_ON, 1).map(Move::by_event),
            ON if select.outcome(1) == Status::Succeeded => select.go(&AT_OFF, 1),
            _ => None,
        }
    }
    fn tasks(&self, state: StateId) -> usize {
        usize::from(state == ON)
    }
    fn enter(&self, state: StateId, board: &mut Board) {
        if state == ON {
            board.open(ON, 0, 0);
        }
    }
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state == ON {
            let said = board.status(ON, 0);
            level.required(0, || said);
        }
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
}

fn rig() -> Result<Rig, Box<dyn Error>> {
    let mut declared = TagDeclarations::default();
    for name in LEVER.tag_names() {
        declared.add(name).map_err(|_| "a tag")?;
    }
    let table = TagTable::build(&declared).map_err(|_| "the table")?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&declared).map_err(|_| "the table")?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    Ok(Rig {
        world,
        owner,
        table,
    })
}

impl Rig {
    fn lever(&self) -> Result<CompiledTree, Box<dyn Error>> {
        let bound = Compiled::bind(&LEVER, &self.table)?;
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
            holdings: None,
            observed: Default::default(),
        }
    }

    fn holds(&self, name: &str) -> u32 {
        let tag = self.table.find(name);
        match (tag, self.world.tags(self.owner)) {
            (Some(tag), Some(tags)) => tags.count_exact(tag),
            _ => u32::MAX,
        }
    }

    fn give_key(&mut self) -> Outcome {
        let key = self.table.find("Has.Key").ok_or("no key tag")?;
        self.world.add_tag(self.owner, key);
        Ok(())
    }
}

#[test]
fn a_bound_tree_asks_the_game_and_holds_its_tags() -> Outcome {
    let mut rig = rig()?;
    let mut lever = rig.lever()?;
    lever.start(&mut rig.actor())?;
    assert_eq!(lever.active(), AT_OFF);
    lever.post(EventId(0))?;
    let report = lever.tick(0.1, &mut rig.actor())?;
    assert_eq!(report.unhandled, Some(EventId(0)), "no key");
    rig.give_key()?;
    lever.post(EventId(0))?;
    lever.tick(0.1, &mut rig.actor())?;
    assert_eq!(lever.active(), AT_ON);
    assert_eq!(rig.holds("State.Open"), 1);
    let news: Vec<_> = lever.memory_mut().news().collect();
    assert_eq!(news, [(ON, 0, Some(0))]);
    assert_eq!(lever.memory_mut().news().count(), 0, "told once");

    assert!(lever.memory_mut().complete(0, true));
    assert!(!lever.memory_mut().complete(0, true), "it has an answer");
    lever.tick(0.1, &mut rig.actor())?;
    lever.tick(0.1, &mut rig.actor())?;
    assert_eq!(lever.active(), AT_OFF);
    assert_eq!(rig.holds("State.Open"), 0);
    Ok(())
}

#[test]
fn a_tag_the_game_does_not_declare_is_refused_at_binding() -> Outcome {
    let table = TagTable::build(&TagDeclarations::default()).map_err(|_| "the table")?;
    let refused = Compiled::bind(&LEVER, &table).map(|_| ());
    assert_eq!(refused, Err(BindError::Tag("Has.Key")));
    Ok(())
}

#[test]
fn a_saved_pending_task_is_restored_without_being_told_again() -> Outcome {
    let mut rig = rig()?;
    rig.give_key()?;
    let mut lever = rig.lever()?;
    lever.start(&mut rig.actor())?;
    lever.post(EventId(0))?;
    lever.tick(0.1, &mut rig.actor())?;
    let record = lever.save()?;
    lever.stop(&mut rig.actor());

    let mut back = rig.lever()?;
    back.restore(&record, &mut rig.actor())?;
    assert_eq!(back.active(), AT_ON);
    assert_eq!(rig.holds("State.Open"), 1);
    assert_eq!(back.memory_mut().news().count(), 0);
    assert_eq!(
        back.memory().pending().collect::<Vec<_>>(),
        [(ON, 0, Some(0))]
    );
    assert!(back.memory_mut().complete(0, true));
    back.tick(0.1, &mut rig.actor())?;
    back.tick(0.1, &mut rig.actor())?;
    assert_eq!(back.active(), AT_OFF);
    Ok(())
}

#[test]
fn a_record_that_names_a_task_the_tree_does_not_have_is_refused() -> Outcome {
    let mut rig = rig()?;
    rig.give_key()?;
    let mut lever = rig.lever()?;
    lever.start(&mut rig.actor())?;
    lever.post(EventId(0))?;
    lever.tick(0.1, &mut rig.actor())?;
    let record = lever.save()?;
    let body = record.get(18..).ok_or("no body")?;
    let mut changed = body.to_vec();
    let name_at = changed.len() - 8 - 1 - 1 - 2;
    if let Some(place) = changed.get_mut(name_at) {
        *place = 9;
    }
    let mut out = snapshot::Writer::new(u32::from_le_bytes(*b"STS1"), 1);
    for byte in changed {
        out.u8(byte);
    }
    let bad = out.finish().map_err(|_| "it did not seal")?;
    let refused = lever.restore(&bad, &mut rig.actor()).map(|_| ());
    assert!(
        matches!(refused, Err(RestoreError::Record(_))),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn warmed_ticks_of_a_bound_tree_ask_the_heap_for_nothing() -> Outcome {
    let mut rig = rig()?;
    rig.give_key()?;
    let mut lever = rig.lever()?;
    lever.start(&mut rig.actor())?;
    let run = |lever: &mut CompiledTree, rig: &mut Rig| -> Outcome {
        for _ in 0..4 {
            lever.post(EventId(0))?;
            lever.tick(0.1, &mut rig.actor())?;
            lever.memory_mut().complete(0, true);
            lever.tick(0.1, &mut rig.actor())?;
            lever.tick(0.1, &mut rig.actor())?;
        }
        Ok(())
    };
    run(&mut lever, &mut rig)?;
    let mut result = Ok(());
    let counted = allocation_counter::measure(|| result = run(&mut lever, &mut rig));
    result?;
    assert_eq!(counted.count_total, 0);
    Ok(())
}

#[test]
fn each_wait_of_a_game_task_is_answered_by_itself() -> Outcome {
    let mut board = Board::default();
    board.open(OFF, 0, 0);
    board.open(ON, 0, 0);
    let held: Vec<_> = board.waiting().collect();
    let [(first, OFF, 0, 0), (second, ON, 0, 0)] = held[..] else {
        return Err("two waits of one name".into());
    };
    assert_ne!(first, second);
    assert!(board.complete_wait(second, true));
    assert!(!board.complete_wait(second, true), "it has an answer");
    assert_eq!(board.status(OFF, 0), Status::Running);
    assert_eq!(board.status(ON, 0), Status::Succeeded);
    assert!(board.complete_wait(first, false));
    assert_eq!(board.waiting().count(), 0);
    Ok(())
}
