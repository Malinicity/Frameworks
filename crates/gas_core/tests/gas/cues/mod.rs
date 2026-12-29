//! Cues: what they are told, who handles them and when they stop.

use crate::abilities::small;
use crate::abilities::tasks::{Waits, waiter};
use crate::attributes::fixture::HEALTH;
use crate::world::fixture::{Fail, Outcome, Rig, add, infinite, instant};
use gas_core::attributes::AttributeRef;
use gas_core::cues::{CueCatalog, CueFlags, CueKey, CuePlaybacks};
use gas_core::effects::{Actor, CueBinding, CueKind, EffectDefinition};
use gas_core::signals::{CueParams, Place, TargetData, TargetHit};
use gas_core::tags::{TagChange, TagDeclarations, TagId, TagTable};
use gas_core::targeting::TargetReport;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, Command, CuePhase, Flow, Notice, Payload, Wait,
};
use std::rc::Rc;

fn binding(tag: TagId, kind: CueKind) -> CueBinding {
    CueBinding {
        tag,
        kind,
        magnitude_attribute: None,
        min_level: 0.0,
        max_level: 1.0,
        local_only: false,
    }
}

fn with_cue(mut made: EffectDefinition, cue: CueBinding) -> EffectDefinition {
    made.cues.push(cue);
    made
}

fn direct(rig: &Rig) -> Vec<CuePhase> {
    rig.heard
        .0
        .borrow()
        .iter()
        .filter_map(|notice| match notice {
            Notice::DirectCue { phase, .. } => Some(*phase),
            _ => None,
        })
        .collect()
}

#[test]
fn parameters_are_read_from_the_spec_and_the_binding() -> Outcome {
    let mut rig = small()?;
    let mut measured = binding(rig.tags.marked, CueKind::OnApplication);
    measured.magnitude_attribute = Some(AttributeRef {
        set: None,
        attribute: HEALTH,
    });
    measured.max_level = 200.0;
    let hurt = Rc::new(with_cue(instant(vec![add(HEALTH, -20.0)]), measured));
    let mut data = TargetData::new();
    data.push(TargetHit::on(rig.actor).at(Place::Plane {
        position: [3.0, 4.0],
        normal: [0.0, 1.0],
    }));
    assert_eq!(
        rig.world.add_tag(rig.actor, rig.tags.burning),
        TagChange::Added
    );
    let spec = rig.world.make_spec(Some(rig.actor), &hurt, 2.0);
    let mut report = TargetReport::default();
    rig.world
        .apply_to_targets(rig.actor, &spec, &data, &mut report);
    let sent = rig
        .heard
        .0
        .borrow()
        .iter()
        .find_map(|notice| match notice {
            Notice::Cue {
                spec,
                handle,
                binding,
                ..
            } => Some((Rc::clone(spec), *handle, *binding)),
            _ => None,
        })
        .ok_or(Fail::Missing)?;
    let params = rig
        .world
        .cue_params(rig.actor, &sent.0, sent.1, sent.2)
        .ok_or(Fail::Missing)?;
    assert_eq!(params.tag, rig.tags.marked);
    assert_eq!(params.target, Some(rig.actor));
    assert_eq!(params.instigator, Some(Actor::Entity(rig.actor)));
    let health = rig.current(HEALTH)?;
    assert_eq!(params.raw_magnitude, health);
    assert_eq!(params.normalized_magnitude, health / 200.0);
    assert_eq!(params.effect_level, 2.0);
    assert!(params.target_tags.contains(&rig.tags.burning));
    let place = params.hit.and_then(|hit| hit.place);
    assert_eq!(place.map(|place| place.position()), Some([3.0, 4.0, 0.0]));
    // A value the caller keeps is told the same, whatever it held before.
    let mut kept = CueParams::new(rig.tags.burning).at([1.0, 2.0, 3.0]);
    kept.source_tags.push(rig.tags.burning);
    kept.target_tags.extend([rig.tags.marked; 3]);
    let world = &rig.world;
    assert!(world.fill_cue_params(rig.actor, &sent.0, sent.1, sent.2, &mut kept));
    assert_eq!(kept, params);
    // A cue the effect has not leaves it as it was.
    assert!(!world.fill_cue_params(rig.actor, &sent.0, sent.1, 9, &mut kept));
    assert_eq!(kept, params);
    Ok(())
}

#[test]
fn a_cue_resolves_to_the_nearest_handler_unless_a_level_stops_it() -> Outcome {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let root = table.intern("Cue.Hit")?;
    let fire = table.intern("Cue.Hit.Fire")?;
    let big = table.intern("Cue.Hit.Fire.Big")?;
    let ice = table.intern("Cue.Hit.Ice")?;
    let mut catalog = CueCatalog::default();
    assert_eq!(catalog.resolve(&table, big), None);
    catalog.handle(root, CueFlags::default());
    assert_eq!(catalog.resolve(&table, big), Some(root));
    catalog.handle(fire, CueFlags::default());
    assert_eq!(catalog.resolve(&table, big), Some(fire));
    catalog.stop(ice);
    assert_eq!(catalog.resolve(&table, ice), None);
    assert_eq!(catalog.resolve(&table, root), Some(root));
    Ok(())
}

#[test]
fn playbacks_match_by_what_the_flags_call_unique() -> Outcome {
    let rig = small()?;
    let key = CueKey {
        tag: rig.tags.marked,
        target: Actor::Object(1),
        instigator: Some(Actor::Object(2)),
        source_object: None,
    };
    let mut playbacks = CuePlaybacks::default();
    let first = playbacks.begin(key, 7_u32);
    let mut flags = CueFlags::default();
    assert_eq!(playbacks.matching(&key, &flags), None);
    flags.unique_per_instigator = true;
    assert_eq!(playbacks.matching(&key, &flags), Some(first));
    let other = CueKey {
        instigator: Some(Actor::Object(3)),
        ..key
    };
    assert_eq!(playbacks.matching(&other, &flags), None);
    assert!(playbacks.is_running(Actor::Object(1), rig.tags.marked));
    assert_eq!(playbacks.ids_for(Actor::Object(1)).count(), 1);
    assert_eq!(playbacks.end(first), Some((key, 7)));
    assert_eq!(playbacks.end(first), None);
    assert!(!playbacks.is_running(Actor::Object(1), rig.tags.marked));
    Ok(())
}

#[test]
fn a_persistent_cue_is_removed_once() -> Outcome {
    let mut rig = small()?;
    let params = CueParams::new(rig.tags.marked);
    assert!(rig.world.execute_cue(rig.actor, params.clone()));
    let first = rig
        .world
        .add_cue(rig.actor, params.clone())
        .ok_or(Fail::Missing)?;
    let second = rig.world.add_cue(rig.actor, params).ok_or(Fail::Missing)?;
    assert_ne!(first, second);
    assert!(rig.world.remove_cue(rig.actor, first));
    assert!(!rig.world.remove_cue(rig.actor, first));
    rig.world.remove_all_cues(rig.actor);
    rig.world.remove_all_cues(rig.actor);
    assert_eq!(
        direct(&rig),
        [
            CuePhase::Execute,
            CuePhase::Add,
            CuePhase::Add,
            CuePhase::Remove,
            CuePhase::Remove,
        ]
    );
    Ok(())
}

/// Plays one cue, keeps two running and stops one of them itself.
struct Cuer(TagId);

impl Ability for Cuer {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        cx.execute_cue(self.0);
        cx.add_cue(self.0);
        if let Some(own) = cx.add_cue(self.0) {
            cx.remove_cue(own);
        }
        Flow::Waiting
    }
}

#[test]
fn the_cues_of_a_run_stop_with_it() -> Outcome {
    let mut rig = small()?;
    let tag = rig.tags.marked;
    let handle = rig.give(AbilityDefinition::new(Rc::new(move || {
        Some(Box::new(Cuer(tag)) as Box<dyn Ability>)
    })))?;
    let kept = rig
        .world
        .add_cue(rig.actor, CueParams::new(tag))
        .ok_or(Fail::Missing)?;
    let run = rig.start(handle)?;
    assert!(rig.world.end_run(handle, run, false));
    assert_eq!(
        direct(&rig),
        [
            CuePhase::Add,
            CuePhase::Execute,
            CuePhase::Add,
            CuePhase::Add,
            CuePhase::Remove,
            CuePhase::Remove,
        ]
    );
    // What the run did not start is still running.
    assert!(rig.world.remove_cue(rig.actor, kept));
    Ok(())
}

#[test]
fn suppressed_or_disposed_entities_play_nothing() -> Outcome {
    let mut rig = small()?;
    let params = CueParams::new(rig.tags.marked);
    let cued = with_cue(
        infinite(Vec::new()),
        binding(rig.tags.marked, CueKind::Persistent),
    );
    assert!(rig.world.suppress_cues(rig.actor, true));
    assert!(!rig.world.execute_cue(rig.actor, params.clone()));
    assert!(rig.world.add_cue(rig.actor, params.clone()).is_none());
    rig.hold(cued)?;
    assert!(direct(&rig).is_empty());
    assert_eq!(rig.heard.count(|n| matches!(n, Notice::Cue { .. })), 0);
    assert!(rig.world.suppress_cues(rig.actor, false));
    rig.world
        .add_cue(rig.actor, params.clone())
        .ok_or(Fail::Missing)?;
    assert!(rig.world.dispose(rig.actor).is_ok());
    assert_eq!(direct(&rig), [CuePhase::Add, CuePhase::Remove]);
    assert!(!rig.world.execute_cue(rig.actor, params));
    Ok(())
}

#[test]
fn a_waiting_run_receives_the_aim_that_is_submitted() -> Outcome {
    let mut rig = small()?;
    let waits = Waits::of(vec![Wait::TargetData]);
    let handle = rig.give(waiter(&waits))?;
    let run = rig.start(handle)?;
    let mut data = TargetData::new();
    data.push(TargetHit::on(rig.actor));
    let data = Rc::new(data);
    let command = Command::TargetData {
        handle,
        activation: run,
        data: Rc::clone(&data),
    };
    rig.world
        .enqueue(rig.actor, command)
        .map_err(|_| Fail::Missing)?;
    rig.world.flush_commands(rig.actor);
    assert!(matches!(
        waits.last(),
        Some((_, Payload::Target(got))) if got == data
    ));
    Ok(())
}

#[test]
fn a_handler_can_be_dropped_and_playbacks_ended_by_what_they_hold() -> Outcome {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let hit = table.intern("Cue.Hit")?;
    let mut catalog = CueCatalog::default();
    catalog.handle(hit, CueFlags::default());
    assert!(catalog.unhandle(hit));
    assert!(!catalog.unhandle(hit));
    assert_eq!(catalog.resolve(&table, hit), None);
    let key = CueKey {
        tag: hit,
        target: Actor::Object(1),
        instigator: None,
        source_object: None,
    };
    let mut playbacks = CuePlaybacks::default();
    let (first, second) = (playbacks.begin(key, 1_u32), playbacks.begin(key, 2));
    playbacks.end_where(|held| *held == 1);
    assert_eq!(playbacks.end(first), None);
    assert_eq!(playbacks.end(second), Some((key, 2)));
    Ok(())
}
