//! The derived lists against a plain walk of the effect list, which only this module has, and
//! how many effects the three searches read.

use super::super::{EntitySetup, Limits, Listener, Notice, World, WorldConfig};
use super::{StackKey, key_of};
use crate::effects::{
    ActiveEffect, Component, DurationPolicy, EffectDefinition, EffectQuery, Stacking, StackingType,
};
use crate::identity::{EffectHandle, EntityId};
use crate::tags::{Operator, TagDeclarations, TagId, TagQuery, TagQueryExpression, TagTable};
use crate::values::RandomSource;
use std::cell::Cell;
use std::rc::Rc;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

mod order;

#[derive(Debug)]
struct Unbuilt;

#[derive(Clone, Copy)]
struct Tags {
    parent: TagId,
    marked: TagId,
    stunned: TagId,
    burning: TagId,
    unrelated: TagId,
}

fn world(effects: u16) -> Result<(World, EntityId, Tags), Unbuilt> {
    let mut table = TagTable::build(&TagDeclarations::default()).map_err(|_| Unbuilt)?;
    let mut intern = |name| table.intern(name).map_err(|_| Unbuilt);
    let marked = intern("State.Marked")?;
    let stunned = intern("State.Stunned")?;
    let burning = intern("State.Burning")?;
    let unrelated = intern("Other.Unrelated")?;
    let parent = table.find("State").ok_or(Unbuilt)?;
    let mut world = World::new(WorldConfig {
        limits: Limits {
            effects,
            ..Limits::default()
        },
        table,
        random: Box::new(Still),
    })
    .map_err(|_| Unbuilt)?;
    let actor = world.spawn(&EntitySetup::default()).map_err(|_| Unbuilt)?;
    let tags = Tags {
        parent,
        marked,
        stunned,
        burning,
        unrelated,
    };
    Ok((world, actor, tags))
}

fn query(operator: Operator, tag: TagId) -> TagQuery {
    TagQuery::new(TagQueryExpression {
        operator,
        tags: vec![tag],
        expressions: Vec::new(),
    })
}

fn infinite(components: Vec<Component>) -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.components = components;
    Rc::new(made)
}

fn requiring(ongoing: TagQuery, removal: TagQuery) -> Rc<EffectDefinition> {
    infinite(vec![Component::Requirements {
        application: TagQuery::default(),
        ongoing,
        removal,
    }])
}

/// Keeps out effects that carry `tag` as their own; none of these tests makes one.
fn ward(tag: TagId) -> Rc<EffectDefinition> {
    infinite(vec![Component::Immunity(EffectQuery {
        asset_tags: query(Operator::AnyOf, tag),
        ..EffectQuery::default()
    })])
}

fn stacking() -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.stacking = Stacking {
        kind: StackingType::AggregateByTarget,
        ..Stacking::default()
    };
    Rc::new(made)
}

/// What the lists and the judgements must say, read from the effect list alone.
fn agrees(world: &World, actor: EntityId, tags: Tags) -> Result<(), Unbuilt> {
    let held = world.entity(actor).ok_or(Unbuilt)?;
    let at = |wanted: &dyn Fn(&ActiveEffect) -> bool| -> Vec<u16> {
        (0u16..)
            .zip(&held.effects)
            .filter(|(_, active)| wanted(active))
            .map(|(position, _)| position)
            .collect()
    };
    let mut stacks: Vec<(StackKey, u16)> = (0u16..)
        .zip(&held.effects)
        .filter_map(|(position, active)| key_of(active).map(|key| (key, position)))
        .collect();
    stacks.sort_unstable();
    assert_eq!(held.stacks, stacks);
    let immune = at(&|active| active.spec().definition.immunity().is_some());
    assert_eq!(held.immunes, immune);
    assert_eq!(held.places.len(), held.effects.len());
    for (position, active) in held.effects.iter().enumerate() {
        let handle = active.handle().ok_or(Unbuilt)?;
        assert_eq!(held.position(handle), Some(position));
    }
    let modifiers = held.effects.iter().map(|one| one.contributions().len());
    assert_eq!(held.modifiers_held(), modifiers.sum::<usize>());
    let mut found = Vec::new();
    for tag in [
        tags.parent,
        tags.marked,
        tags.stunned,
        tags.burning,
        tags.unrelated,
    ] {
        held.requirement_candidates(&[tag], &world.table, &mut found);
        let walked = at(&|active| {
            let definition = &active.spec().definition;
            world
                .table
                .family(tag)
                .any(|member| definition.requirement_mentions(member))
        });
        assert_eq!(found, walked, "{tag:?}");
    }
    // A negative requirement is a requirement like any other: every effect holds exactly while
    // its own says so, and none that asks to leave is still there.
    for active in &held.effects {
        let definition = &active.spec().definition;
        let holds = definition
            .ongoing_query()
            .is_none_or(|wanted| wanted.matches(&held.tags));
        assert_eq!(active.inhibited(), !holds);
        assert!(
            definition
                .removal_query()
                .is_none_or(|wanted| !wanted.matches(&held.tags))
        );
    }
    Ok(())
}

/// Takes one effect off while the first change of inhibition is announced.
struct Takes(Cell<Option<EffectHandle>>);

impl Listener for Takes {
    fn notify(&self, world: &mut World, _: EntityId, notice: &Notice) {
        if matches!(notice, Notice::InhibitionChanged { .. })
            && let Some(handle) = self.0.take()
        {
            assert!(world.remove_effect(handle, None).is_ok());
        }
    }
}

#[test]
fn the_lists_agree_with_a_walk_through_removal_rollback_and_cleanup() -> Result<(), Unbuilt> {
    let (mut world, actor, tags) = world(64)?;
    let none = TagQuery::default;
    let plain = infinite(Vec::new());
    let earlier = world.apply(actor, None, &plain, 1.0).handle;
    let granting = infinite(vec![Component::TargetTags(vec![tags.unrelated])]);
    let spare = world.apply(actor, None, &granting, 1.0).handle;
    world.apply(actor, None, &stacking(), 1.0);
    world.apply(actor, None, &ward(tags.burning), 1.0);
    // Each of these waits for something else: a tag, the absence of one, the tag above one, and
    // one leaves when its tag comes.
    for made in [
        requiring(query(Operator::AnyOf, tags.marked), none()),
        requiring(query(Operator::NoneOf, tags.stunned), none()),
        requiring(query(Operator::AnyOf, tags.parent), none()),
        requiring(none(), query(Operator::AnyOf, tags.burning)),
    ] {
        assert!(world.apply(actor, None, &made, 1.0).handle.is_some());
        agrees(&world, actor, tags)?;
    }
    let takes = Rc::new(Takes(Cell::new(earlier)));
    world.listen(actor, takes.clone());
    for tag in [tags.marked, tags.stunned] {
        world.add_tag(actor, tag);
        agrees(&world, actor, tags)?;
        world.remove_tag(actor, tag);
        agrees(&world, actor, tags)?;
    }
    assert!(takes.0.get().is_none());
    assert!(earlier.and_then(|handle| world.effect(handle)).is_none());

    // A purge taken and put back, as an application that is refused afterwards does.
    let before = world.effects(actor).len();
    let purge = EffectQuery {
        granted_tags: query(Operator::AnyOf, tags.unrelated),
        ..EffectQuery::default()
    };
    let staged = world.stage_purge(actor, &purge);
    assert_eq!(world.effects(actor).len() + 1, before);
    assert!(spare.and_then(|handle| world.effect(handle)).is_none());
    agrees(&world, actor, tags)?;
    assert!(world.restore_purge(actor, staged));
    assert_eq!(world.effects(actor).len(), before);
    assert!(spare.and_then(|handle| world.effect(handle)).is_some());
    agrees(&world, actor, tags)?;

    world.add_tag(actor, tags.burning);
    agrees(&world, actor, tags)?;
    assert!(world.reset(actor).is_ok());
    agrees(&world, actor, tags)?;
    Ok(())
}

/// What one change moves is followed to its end even where the one that depends stands before
/// the one it depends on.
#[test]
fn a_change_reaches_the_dependents_of_what_it_moved() -> Result<(), Unbuilt> {
    let (mut world, actor, tags) = world(64)?;
    let grants = |tag| Component::TargetTags(vec![tag]);
    let waits = |ongoing| Component::Requirements {
        application: TagQuery::default(),
        ongoing,
        removal: TagQuery::default(),
    };
    for made in [
        infinite(vec![waits(query(Operator::AnyOf, tags.burning))]),
        infinite(vec![
            waits(query(Operator::AnyOf, tags.marked)),
            grants(tags.burning),
        ]),
        infinite(vec![
            waits(query(Operator::NoneOf, tags.stunned)),
            grants(tags.marked),
        ]),
    ] {
        assert!(world.apply(actor, None, &made, 1.0).handle.is_some());
        agrees(&world, actor, tags)?;
    }
    let inhibited = |world: &World| {
        world
            .effects(actor)
            .iter()
            .filter(|active| active.inhibited())
            .count()
    };
    assert_eq!(inhibited(&world), 0);
    world.add_tag(actor, tags.stunned);
    assert_eq!(inhibited(&world), 3);
    agrees(&world, actor, tags)?;
    world.remove_tag(actor, tags.stunned);
    assert_eq!(inhibited(&world), 0);
    agrees(&world, actor, tags)
}

/// The original's own comparison (`test_the_indexed_candidate_is_the_one_the_scan_finds`): joining
/// by target, by source from the same and from another, and not stacking at all.
#[test]
fn the_candidate_is_the_one_a_scan_finds() -> Result<(), Unbuilt> {
    let (mut world, actor, _) = world(64)?;
    let other = world.spawn(&EntitySetup::default()).map_err(|_| Unbuilt)?;
    let third = world.spawn(&EntitySetup::default()).map_err(|_| Unbuilt)?;
    let by_target = stacking();
    let mut by_source = EffectDefinition::new(DurationPolicy::Infinite);
    by_source.stacking = Stacking {
        kind: StackingType::AggregateBySource,
        ..Stacking::default()
    };
    let by_source = Rc::new(by_source);
    let never = infinite(Vec::new());
    for (made, source) in [(&by_target, actor), (&by_source, other), (&never, actor)] {
        assert!(world.apply(actor, Some(source), made, 1.0).handle.is_some());
    }
    for (made, source) in [
        (&by_target, actor),
        (&by_source, other),
        (&by_source, third),
        (&never, actor),
    ] {
        let spec = world.make_spec(Some(source), made, 1.0);
        let scanned = world
            .effects(actor)
            .iter()
            .find(|active| {
                made.stacking.kind != StackingType::None
                    && Rc::ptr_eq(&active.spec().definition, made)
                    && (made.stacking.kind != StackingType::AggregateBySource
                        || active.spec.source == spec.source)
            })
            .and_then(ActiveEffect::handle);
        assert_eq!(world.stack_candidate(actor, &spec), scanned);
    }
    Ok(())
}

#[test]
fn a_reset_leaves_no_entry_behind() -> Result<(), Unbuilt> {
    let (mut world, actor, tags) = world(64)?;
    let joined = stacking();
    let waits = requiring(query(Operator::AnyOf, tags.marked), TagQuery::default());
    for _ in 0..3 {
        world.apply(actor, None, &joined, 1.0);
        world.apply(actor, None, &waits, 1.0);
        world.apply(actor, None, &ward(tags.burning), 1.0);
        assert!(world.reset(actor).is_ok());
        let held = world.entity(actor).ok_or(Unbuilt)?;
        assert_eq!(
            (held.stacks.len(), held.immunes.len(), held.needy.len()),
            (0, 0, 0)
        );
    }
    Ok(())
}

/// What each search reads for `tag` and `key`: of stacks, immunities and requirements.
fn read(world: &World, actor: EntityId, key: StackKey, tag: TagId) -> Result<[usize; 3], Unbuilt> {
    let held = world.entity(actor).ok_or(Unbuilt)?;
    let mut waiting = Vec::new();
    held.requirement_candidates(&[tag], &world.table, &mut waiting);
    Ok([
        held.stack_candidates(key).count(),
        held.immunity_candidates().count(),
        waiting.len(),
    ])
}

/// The candidates of each search, with something that matches and with nothing, against what a
/// walk of the list reads. The counts are of the iterators the world itself uses, taken before
/// their last judgement, and are written to `artifacts/retest/gas-perf/candidates.txt`.
#[test]
fn the_searches_read_their_candidates_and_not_the_crowd() -> Result<(), Unbuilt> {
    let mut report = Vec::new();
    for others in [16u16, 128, 1_000] {
        let (mut world, actor, tags) = world(others.saturating_add(8))?;
        for _ in 0..others {
            let crowd = requiring(query(Operator::AnyOf, tags.unrelated), TagQuery::default());
            assert!(world.apply(actor, None, &crowd, 1.0).handle.is_some());
        }
        let mut handles = Vec::new();
        for made in [
            stacking(),
            ward(tags.burning),
            requiring(query(Operator::AnyOf, tags.marked), TagQuery::default()),
        ] {
            handles.extend(world.apply(actor, None, &made, 1.0).handle);
        }
        let [joined, warding, _] = handles[..] else {
            return Err(Unbuilt);
        };
        let held = world.entity(actor).ok_or(Unbuilt)?;
        let key = held.effects.iter().find_map(key_of).ok_or(Unbuilt)?;
        let walk = held.effects.len();
        // A tag no effect names.
        let present = read(&world, actor, key, tags.marked)?;
        for handle in [joined, warding] {
            assert!(world.remove_effect(handle, None).is_ok());
        }
        let absent = read(&world, actor, key, tags.stunned)?;
        assert_eq!((present, absent), ([1, 1, 1], [0, 0, 0]));
        for (matching, counts, walk) in [("present", present, walk), ("absent", absent, walk - 2)] {
            for (name, count) in ["stack", "immunity", "requirement"].iter().zip(counts) {
                report.push(
                    [
                        name,
                        " crowd=",
                        &others.to_string(),
                        " match=",
                        matching,
                        " walk=",
                        &walk.to_string(),
                        " candidates=",
                        &count.to_string(),
                    ]
                    .concat(),
                );
            }
        }
    }
    let root = std::path::Path::new("../../artifacts/retest/gas-perf");
    std::fs::create_dir_all(root).map_err(|_| Unbuilt)?;
    std::fs::write(root.join("candidates.txt"), report.join("\n") + "\n").map_err(|_| Unbuilt)?;
    Ok(())
}
