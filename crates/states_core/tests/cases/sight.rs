//! A query asked again while its state is active: what each look saw is in the
//! variables the conditions read, and a save keeps it.

use super::{Outcome, Quiet, actor, table, written};
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use states_core::{
    Board, Compiled, CompiledTree, Duty, EventId, GasScope, Instance, StateId, TreeCode, Value,
};
use std::error::Error;

const WATCHING: StateId = StateId(1);
const WAITING: StateId = StateId(2);
const STRIKE: StateId = StateId(3);
const SPOT: usize = 0;
const SEEN: usize = 1;
const DISTANCE: usize = 2;
const UNSEEN: usize = 3;
const FAR: Value = Value::Number(f64::MAX);

fn lookout() -> Result<&'static dyn TreeCode, &'static str> {
    let mut trees = written::TREES.iter().copied();
    trees.find(|tree| tree.name() == "Lookout").ok_or("no tree")
}

fn fresh(code: &'static dyn TreeCode) -> Result<CompiledTree, Box<dyn Error>> {
    let bound = Compiled::bind(code, &table()?)?;
    Ok(Instance::with_scope(
        bound,
        Board::default(),
        0,
        GasScope::default(),
    ))
}

#[test]
fn a_watch_is_asked_again_and_its_conditions_read_what_it_saw() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let code = lookout()?;
    let Some(Duty::Watch("Flank", sight)) = code.duty(WATCHING, 0) else {
        return Err("the watch is not asked of the host".into());
    };
    let mut tree = fresh(code)?;
    let leaf = |tree: &CompiledTree| tree.active().last().copied();
    let value = |tree: &CompiledTree, at| tree.memory().value(at);
    let asked = |tree: &mut CompiledTree| tree.memory_mut().news().collect::<Vec<_>>();
    tree.start(&mut actor(&mut world, owner))?;
    assert_eq!(asked(&mut tree), [(WATCHING, 0, None)]);

    // Nothing was seen yet: nothing is near, and it was long ago.
    let mut tick = |tree: &mut CompiledTree| tree.tick(0.1, &mut actor(&mut world, owner));
    tick(&mut tree)?;
    assert_eq!(leaf(&tree), Some(WAITING));
    assert_eq!(value(&tree, UNSEEN), Some(FAR));
    assert_eq!(asked(&mut tree), [], "not due yet");
    tick(&mut tree)?;
    tick(&mut tree)?;
    assert_eq!(asked(&mut tree), [(WATCHING, 0, None)], "a quarter second");

    // Seen, but beyond reach.
    assert!(tree.memory_mut().see(sight, Some(([3.0, 0.0, 0.0], 3.0))));
    tick(&mut tree)?;
    assert_eq!(leaf(&tree), Some(WAITING));
    assert_eq!(value(&tree, SEEN), Some(Value::Flag(true)));
    assert_eq!(value(&tree, DISTANCE), Some(Value::Number(3.0)));
    assert_eq!(value(&tree, UNSEEN), Some(Value::Number(0.1)));

    // Within reach.
    assert!(tree.memory_mut().see(sight, Some(([1.5, 0.0, 0.0], 1.5))));
    tick(&mut tree)?;
    assert_eq!(leaf(&tree), Some(STRIKE));

    // Lost: the place stays, it is far again, and the seconds go on.
    assert!(tree.memory_mut().see(sight, None));
    tick(&mut tree)?;
    tick(&mut tree)?;
    assert_eq!(value(&tree, SEEN), Some(Value::Flag(false)));
    assert_eq!(value(&tree, DISTANCE), Some(FAR));
    assert_eq!(value(&tree, SPOT), Some(Value::Place([1.5, 0.0, 0.0])));
    assert_eq!(value(&tree, UNSEEN), Some(Value::Number(0.1 + 0.1 + 0.1)));
    tree.post(EventId(0))?;
    tick(&mut tree)?;
    tick(&mut tree)?;
    assert_eq!(leaf(&tree), Some(WAITING), "nothing is within reach");

    // A save keeps the seconds, and the next look is asked when it is due.
    let unseen = value(&tree, UNSEEN);
    let record = tree.save()?;
    let mut back = fresh(code)?;
    back.restore(&record, &mut actor(&mut world, owner))?;
    assert_eq!(back.memory().value(UNSEEN), unseen);
    assert_eq!(back.memory().value(SEEN), Some(Value::Flag(false)));
    assert_eq!(asked(&mut back), [], "a restore asks for nothing");
    let mut looks = 0;
    for _ in 0..5 {
        back.tick(0.1, &mut actor(&mut world, owner))?;
        looks += back.memory_mut().news().count();
    }
    assert_eq!(looks, 2, "half a second holds two looks");

    // Warmed, a tick and a look allocate nothing.
    let mut failed = None;
    let counted = allocation_counter::measure(|| {
        for _ in 0..8 {
            let ran = back.tick(0.1, &mut actor(&mut world, owner));
            failed = ran.err().map(|_| "a tick").or(failed);
            back.memory_mut().news().for_each(drop);
            back.memory_mut().see(sight, Some(([3.0, 0.0, 0.0], 3.0)));
        }
    });
    assert_eq!(failed, None);
    assert_eq!(counted.count_total, 0);
    Ok(())
}
