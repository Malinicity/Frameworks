//! Entering, replacing, refusing and releasing a scope on warmed storage.

use allocation_counter::measure;
use gas_core::effects::{Component, DurationPolicy, EffectDefinition};
use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagError, TagId, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, ScopeHold, ScopeRefusal, ScopeSet, World, WorldConfig};
use std::error::Error;
use std::rc::Rc;

struct Half;

impl RandomSource for Half {
    fn randf(&mut self) -> f32 {
        0.5
    }
}

fn set(tag: TagId, granted: TagId) -> ScopeSet {
    let mut effect = EffectDefinition::new(DurationPolicy::Infinite);
    effect.components.push(Component::TargetTags(vec![granted]));
    ScopeSet {
        tags: vec![tag],
        effects: vec![Rc::new(effect)],
    }
}

fn swap(
    world: &mut World,
    owner: EntityId,
    holds: &mut [ScopeHold],
    entering: &[Option<&ScopeSet>],
) -> Result<(), ScopeRefusal> {
    let change = world.stage_scope(owner, holds, entering)?;
    world.publish_scope(change);
    Ok(())
}

fn tags() -> Result<(TagTable, TagId, TagId), TagError> {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let first = table.intern("State.Stunned")?;
    let second = table.intern("State.Burning")?;
    Ok((table, first, second))
}

#[test]
fn warmed_scope_changes_do_not_allocate() -> Result<(), Box<dyn Error>> {
    let (table, first, second) = tags().map_err(|_| "no tags")?;
    let mut world = World::new(WorldConfig {
        limits: gas_core::world::Limits {
            effects: 2,
            ..Default::default()
        },
        table,
        random: Box::new(Half),
    })
    .map_err(|_| "no world")?;
    let owner = world
        .spawn(&EntitySetup::default())
        .map_err(|_| "no entity")?;
    let (one, other) = (set(first, second), set(second, first));
    let too_much = ScopeSet {
        tags: Vec::new(),
        effects: vec![one.effects[0].clone(); 3],
    };
    let mut holds = [ScopeHold::with_capacity(4, 4)];
    let mut refused = 0;
    let mut cycle = || -> Result<(), ScopeRefusal> {
        swap(&mut world, owner, &mut holds, &[Some(&one)])?;
        swap(&mut world, owner, &mut holds, &[Some(&other)])?;
        if swap(&mut world, owner, &mut holds, &[Some(&too_much)]) == Err(ScopeRefusal::Full) {
            refused += 1;
        }
        swap(&mut world, owner, &mut holds, &[])
    };
    for _ in 0..2 {
        cycle().map_err(|_| "a warming cycle was refused")?;
    }
    let mut failed = None;
    let used = measure(|| {
        for _ in 0..16 {
            if let Err(refusal) = cycle() {
                failed = Some(refusal);
            }
        }
    });
    assert_eq!(failed, None);
    assert_eq!(refused, 18);
    assert_eq!(used.count_total, 0);
    Ok(())
}
