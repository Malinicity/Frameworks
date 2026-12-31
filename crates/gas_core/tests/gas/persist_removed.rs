//! Records that name effects and abilities the game no longer has.

use crate::abilities::{Script, ability};
use crate::attributes::fixture::{ATTACK, DEFENSE, HEALTH, MANA, MAX_HEALTH, MAX_MANA};
use crate::persist_runs::{game, game_named};
use crate::world::fixture::{Dice, Fail, Outcome, infinite, rig, spawn};
use gas_core::effects::{AbilityGrant, Component, EffectSpec, GrantRemoval};
use gas_core::library::Library;
use gas_core::net::Catalog;
use gas_core::signals::{CueParams, EffectContext, EventData};
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{ActivationContext, Command, Derived, GrantOptions, Limits};
use gas_core::world::{RestoreError, World, WorldConfig};
use snapshot::Writer;
use std::rc::Rc;

/// What is left of a game that removed every effect and ability.
fn bare() -> Result<Library, Fail> {
    let mut library = Library::default();
    let attributes = [
        ("Health", HEALTH),
        ("MaxHealth", MAX_HEALTH),
        ("Attack", ATTACK),
        ("Defense", DEFENSE),
        ("Mana", MANA),
        ("MaxMana", MAX_MANA),
    ];
    for (name, id) in attributes {
        library.attribute(name, id).map_err(|_| Fail::Missing)?;
    }
    Ok(library)
}

#[test]
fn removed_effects_and_abilities_are_left_out_and_named() -> Outcome {
    let mut old = game(|_, _| {})?;
    let actor = old.rig.actor;
    let handle = old.give()?;
    let aura = Rc::clone(old.library.find_effect("Aura").ok_or(Fail::Missing)?);
    old.rig.world.apply(actor, None, &aura, 1.0);
    let activation = old.start(handle)?;
    let cancel = Command::Cancel { handle, activation };
    let queued = old.rig.world.enqueue_after(actor, 1.0, cancel);
    queued.map_err(|_| Fail::Missing)?;
    let saved = old.save(actor).map_err(|_| Fail::Missing)?;

    let mut now = rig()?;
    let library = bare()?;
    library.publish(&mut now.world);
    // Another game's record is still refused: none of its attributes are known.
    let refused = now.world.restore(now.actor, &Catalog::default(), &saved);
    assert_eq!(refused, Err(RestoreError::UnknownName));
    let restored = now.world.restore(now.actor, library.catalog(), &saved);
    let gone = [
        "effect Aura",
        "effect cooldown of Channel",
        "ability Channel",
    ];
    assert_eq!(restored, Ok(gone.map(str::to_owned).to_vec()));
    assert_eq!(now.world.effects(now.actor).len(), 0);
    assert_eq!(now.world.abilities(now.actor).count(), 0);
    // The command that named the run of a removed ability went with it.
    assert_eq!(now.world.pending_commands(now.actor), 0);
    let tags = now.world.tags(now.actor).ok_or(Fail::Missing)?;
    assert_eq!(tags.count_exact(now.tags.marked), 0);
    assert_eq!(tags.count_exact(now.tags.stunned), 0);
    let attributes = now.world.attributes(now.actor).ok_or(Fail::Missing)?;
    assert_eq!(attributes.current(MANA), Some(40.0));
    Ok(())
}

#[test]
fn a_run_of_an_ability_a_kept_effect_no_longer_grants_is_left_out_and_named() -> Outcome {
    let mut old = game(|channel, _| channel.cooldown_effect = None)?;
    let actor = old.rig.actor;
    let aura = Rc::clone(old.library.find_effect("Aura").ok_or(Fail::Missing)?);
    old.rig.world.apply(actor, None, &aura, 1.0);
    let handle = old.rig.world.abilities(actor).next().ok_or(Fail::Missing)?;
    let activation = old.start(handle)?;
    let cancel = Command::Cancel { handle, activation };
    let context = ActivationContext::default();
    for command in [cancel, Command::Activate { handle, context }] {
        let queued = old.rig.world.enqueue_after(actor, 1.0, command);
        queued.map_err(|_| Fail::Missing)?;
    }
    let saved = old.save(actor).map_err(|_| Fail::Missing)?;

    // The effect grants nothing now, or another ability in the same place.
    for replaced in [false, true] {
        let mut now = rig()?;
        let mut library = bare()?;
        let mut kept = infinite(Vec::new());
        if replaced {
            let other = library.ability("Other", ability(&Script::waiting()));
            kept.components = vec![Component::GrantAbilities(vec![AbilityGrant {
                ability: other.map_err(|_| Fail::Missing)?,
                level: None,
                input: None,
                removal: GrantRemoval::CancelAndRemove,
            }])];
        }
        library.effect("Aura", kept).map_err(|_| Fail::Missing)?;
        library.publish(&mut now.world);
        let restored = now.world.restore(now.actor, library.catalog(), &saved);
        assert_eq!(restored, Ok(vec!["ability Channel".to_owned()]));
        assert_eq!(now.world.effects(now.actor).len(), 1);
        let held = now.world.abilities(now.actor);
        let running: u32 = held
            .filter_map(|handle| now.world.ability(handle))
            .map(|held| held.active_count)
            .sum();
        assert_eq!(running, 0);
        // The cancel went with the run; the activation stays, to be refused.
        assert_eq!(now.world.pending_commands(now.actor), 1);
    }
    Ok(())
}

#[test]
fn a_run_behind_a_removed_one_keeps_its_commands() -> Outcome {
    let mut old = game_named("Old", |channel, _| channel.cooldown_effect = None)?;
    let actor = old.rig.actor;
    let aura = Rc::clone(old.library.find_effect("Old").ok_or(Fail::Missing)?);
    old.rig.world.apply(actor, None, &aura, 1.0);
    let granted = old.rig.world.abilities(actor).next().ok_or(Fail::Missing)?;
    let direct = old.give()?;
    for handle in [granted, direct] {
        let activation = old.start(handle)?;
        let cancel = Command::Cancel { handle, activation };
        let queued = old.rig.world.enqueue_after(actor, 1.0, cancel);
        queued.map_err(|_| Fail::Missing)?;
    }
    let saved = old.save(actor).map_err(|_| Fail::Missing)?;

    let mut now = game(|channel, _| channel.cooldown_effect = None)?;
    let actor = now.rig.actor;
    let restored = now.rig.world.restore(actor, now.library.catalog(), &saved);
    assert_eq!(restored, Ok(vec!["effect Old".to_owned()]));
    assert_eq!((now.running(actor), now.owned(actor)), (1, 1));
    assert_eq!(now.rig.world.pending_commands(actor), 1);
    now.rig.world.advance(actor, 1.1, None);
    assert_eq!(now.ends(actor), [true]);
    Ok(())
}

#[test]
fn a_removed_tag_of_a_kept_effect_grant_or_cue_is_left_out_and_named() -> Outcome {
    let mut old = rig()?;
    let actor = old.actor;
    let (stunned, burning, marked) = (old.tags.stunned, old.tags.burning, old.tags.marked);
    let mut library = bare()?;
    let kept = library.effect("Kept", infinite(Vec::new()));
    kept.map_err(|_| Fail::Missing)?;
    let other = library.ability("Other", ability(&Script::waiting()));
    other.map_err(|_| Fail::Missing)?;
    library.publish(&mut old.world);
    let effect = Rc::clone(library.find_effect("Kept").ok_or(Fail::Missing)?);
    let mut spec = EffectSpec::new(effect, EffectContext::default(), 1.0);
    spec.dynamic_tags = vec![marked];
    spec.set_by_caller(burning, 2.0);
    old.world.apply_spec(actor, &mut spec);
    let granted = Rc::clone(library.find_ability("Other").ok_or(Fail::Missing)?);
    let options = GrantOptions {
        dynamic_tags: vec![marked, stunned],
        ..GrantOptions::default()
    };
    let granted = old.world.grant(actor, &granted, options);
    granted.map_err(|_| Fail::Missing)?;
    // One cue of a tag that stays, and one of a tag that goes.
    for tag in [stunned, marked] {
        let mut cue = CueParams::new(tag);
        cue.matched_tag = Some(marked);
        cue.source_tags = vec![marked, stunned];
        cue.target_tags = vec![burning];
        old.world.add_cue(actor, cue).ok_or(Fail::Missing)?;
    }
    let mut kept_event = EventData::new(stunned);
    kept_event.instigator_tags = Some(vec![marked]);
    let commands = [
        Command::SelfEvent {
            tag: marked,
            magnitude: 1.0,
        },
        Command::Event(EventData::new(burning)),
        Command::Event(kept_event),
    ];
    for command in commands {
        let queued = old.world.enqueue_after(actor, 1.0, command);
        queued.map_err(|_| Fail::Missing)?;
    }
    let saved = old
        .world
        .save(actor, library.catalog(), &Derived::default());
    let saved = saved.map_err(|_| Fail::Missing)?;

    // The game keeps one of the three tags.
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let stunned = table.intern("State.Stunned")?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Dice(0.5)),
    })?;
    let actor = spawn(&mut world)?;
    library.publish(&mut world);
    let restored = world.restore(actor, library.catalog(), &saved);
    let gone = ["tag State.Burning", "tag State.Marked"];
    assert_eq!(restored, Ok(gone.map(str::to_owned).to_vec()));
    assert_eq!(world.effects(actor).len(), 1);
    assert_eq!(world.abilities(actor).count(), 1);
    let cues: Vec<_> = world.added_cues(actor).map(|(_, cue)| cue).collect();
    assert_eq!(cues.len(), 1);
    let cue = cues.first().ok_or(Fail::Missing)?;
    assert_eq!((cue.tag, cue.matched_tag), (stunned, None));
    assert_eq!(cue.source_tags, [stunned]);
    assert!(cue.target_tags.is_empty());
    // The events of removed tags went; the one that stays still waits.
    assert_eq!(world.pending_commands(actor), 1);
    Ok(())
}

#[test]
fn an_older_record_names_a_removed_definition_by_its_number() -> Outcome {
    let mut now = rig()?;
    let library = bare()?;
    // No tags and no effects, one base value and one ability that is not there.
    let mut writer = Writer::new(u32::from_le_bytes(*b"GAS1"), 1);
    writer.u16(0);
    writer.u16(0);
    writer.u16(1);
    writer.bytes(b"Health").map_err(|_| Fail::Missing)?;
    writer.u64(70.0_f64.to_bits());
    writer.u16(1);
    writer.u32(7);
    writer.u64(1.0_f64.to_bits());
    for _ in 0..3 {
        writer.bool(false);
    }
    writer.u16(0);
    let saved = writer.finish().map_err(|_| Fail::Missing)?;
    let restored = now.world.restore(now.actor, library.catalog(), &saved);
    assert_eq!(restored, Ok(vec!["ability #7".to_owned()]));
    Ok(())
}
