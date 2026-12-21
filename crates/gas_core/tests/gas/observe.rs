//! What a debugger reads of an entity and the log of its attributes.

use crate::abilities::{Script, ability, small};
use crate::attributes::fixture::{HEALTH, MANA};
use crate::world::fixture::{Fail, Outcome};
use gas_core::observe::AttributeHistory;

#[test]
fn an_entity_reads_back_as_it_stands() -> Outcome {
    let mut rig = small()?;
    let handle = rig.give(ability(&Script::waiting()))?;
    let seen = rig.world.observe(rig.actor).ok_or(Fail::Missing)?;
    let mana = seen.attributes.iter().find(|row| row.id == MANA);
    assert_eq!(mana.map(|row| (row.base, row.current)), Some((50.0, 50.0)));
    assert_eq!(seen.abilities.len(), 1);
    assert_eq!(seen.abilities[0].handle, handle);
    assert!(!seen.abilities[0].is_running());
    rig.start(handle)?;
    let seen = rig.world.observe(rig.actor).ok_or(Fail::Missing)?;
    assert!(seen.abilities[0].is_running());
    Ok(())
}

#[test]
fn history_keeps_the_newest_changes_and_counts_the_dropped() -> Outcome {
    let mut rig = small()?;
    let (history, listener) =
        AttributeHistory::watch(&mut rig.world, rig.actor, 2).ok_or(Fail::Missing)?;
    for amount in [1.0, 2.0, 3.0] {
        rig.set_base(HEALTH, amount)?;
    }
    assert_eq!((history.len(), history.recorded()), (2, 3));
    let recent = history.recent(0);
    assert_eq!(recent[0].to, 3.0);
    assert_eq!(recent[1].to, 2.0);
    assert_eq!(recent[0].ordinal, 2);
    assert!(history.recent_for(MANA).is_empty());
    assert!(rig.world.unlisten(rig.actor, listener));
    rig.set_base(HEALTH, 9.0)?;
    assert_eq!(history.recorded(), 3);
    Ok(())
}
