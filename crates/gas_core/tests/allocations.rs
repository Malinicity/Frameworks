//! Gameplay operations on warmed storage must not touch the heap.

use allocation_counter::measure;
use gas_core::attributes::{
    AttributeDeclaration, AttributeError, AttributeRef, AttributeRules, Attributes, Contribution,
    ModifierOp, SetDefinition, SetId, WriteJournal,
};
use gas_core::effects::{DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::tags::{
    Operator, TagCounts, TagDeclarations, TagError, TagQuery, TagQueryExpression, TagTable,
};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, Listener, Notice, World, WorldConfig};
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn warmed_tag_work_does_not_allocate() -> Result<(), TagError> {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let tag = table.intern("State.Stunned.Hard")?;
    let other = table.intern("State.Burning")?;
    let query = TagQuery::new(TagQueryExpression {
        operator: Operator::AllOf,
        tags: vec![tag],
        expressions: Vec::new(),
    });
    let mut counts = TagCounts::with_capacity(2);
    let mut heard = 0;
    let used = measure(|| {
        for _ in 0..8 {
            let change = counts.add(&table, tag);
            counts.announce(&table, tag, change, |_| heard += 1);
            counts.add(&table, other);
            assert!(query.matches(&counts) && table.is_a(tag, tag));
            counts.set_exact(&table, other, 3, |_, _| heard += 1);
            counts.clear(&table, other);
            let change = counts.remove(&table, tag);
            counts.announce(&table, tag, change, |_| heard += 1);
        }
    });
    assert_eq!(used.count_total, 0);
    assert!(heard > 0);
    Ok(())
}

#[derive(Debug)]
struct Plain(&'static [(AttributeId, AttributeId)]);

impl AttributeRules for Plain {
    fn dependent_upper_bounds(&self) -> &[(AttributeId, AttributeId)] {
        self.0
    }
}

#[test]
fn warmed_attribute_work_does_not_allocate() -> Result<(), AttributeError> {
    const VALUE: AttributeId = AttributeId::new(0);
    const LIMIT: AttributeId = AttributeId::new(1);
    for bounds in [&[][..], &[(VALUE, LIMIT)][..]] {
        let declared = |id| AttributeDeclaration {
            id,
            base: 10.0,
            meta: false,
        };
        let set = SetDefinition {
            name: SetId::new(0),
            attributes: vec![declared(VALUE), declared(LIMIT)],
            rules: Rc::new(Plain(bounds)),
        };
        let mut held = Attributes::with_capacity(2, 4);
        held.adopt(&set, |_| {})?;
        held.initialize(|_, _| {})?;
        let mut journal = WriteJournal::with_capacity(2);
        let terms = [Contribution {
            attribute: VALUE,
            op: ModifierOp::Add,
            magnitude: 1.0,
            channel: 0,
            modifier_index: 0,
            application: 1,
        }];
        let mut failures = 0;
        let used = measure(|| {
            for turn in 0..8 {
                failures += u32::from(held.add_contributions(&terms).is_err());
                failures += u32::from(held.validate(&terms).is_err());
                failures += u32::from(held.recompose_all(false, |_, _| {}).is_err());
                held.remove_contributions_of(1);
                let Ok(write) = held.stage_base_write(LIMIT, f64::from(turn)) else {
                    failures += 1;
                    continue;
                };
                failures += u32::from(!held.commit_batch(&[write]));
                if let Ok(write) = held.stage_base_write(LIMIT, 99.0) {
                    journal.commit_write(&mut held, &write);
                }
                failures += u32::from(!journal.compensate(&mut held, |_, _| {}));
                journal.reset();
            }
        });
        assert_eq!((used.count_total, failures), (0, 0), "{bounds:?}");
    }
    Ok(())
}

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Debug)]
enum Unbuilt {
    Tags,
    World,
}

/// Counts what it hears, allocating nothing.
#[derive(Default)]
struct Counted(Cell<u32>);

impl Listener for Counted {
    fn notify(&self, _: &mut World, _: EntityId, _: &Notice) {
        self.0.set(self.0.get() + 1);
    }
}

fn ticking() -> Result<(World, EntityId), Unbuilt> {
    const HEALTH: AttributeId = AttributeId::new(0);
    let table = TagTable::build(&TagDeclarations::default()).map_err(|_| Unbuilt::Tags)?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .map_err(|_| Unbuilt::World)?;
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: HEALTH,
            base: 1_000.0,
            meta: false,
        }],
        rules: Rc::new(Plain(&[])),
    };
    let actor = world
        .spawn(&EntitySetup {
            sets: vec![set.into()],
            ..EntitySetup::default()
        })
        .map_err(|_| Unbuilt::World)?;
    let mut drain = EffectDefinition::new(DurationPolicy::Infinite);
    drain.period = 0.5;
    drain.modifiers = vec![Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: HEALTH,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(-1.0)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }];
    world.apply(actor, None, &Rc::new(drain), 1.0);
    Ok((world, actor))
}

#[test]
fn warmed_periodic_ticking_does_not_allocate() -> Result<(), Unbuilt> {
    let (mut world, actor) = ticking()?;
    let heard = Rc::new(Counted::default());
    world.listen(actor, heard.clone());
    for _ in 0..4 {
        world.advance(actor, 0.5, None);
    }
    let before = heard.0.get();
    let used = measure(|| {
        for frame in 0..64 {
            world.advance(actor, 0.25, Some(frame));
        }
    });
    assert_eq!(used.count_total, 0);
    assert!(heard.0.get() >= before + 32);
    Ok(())
}
