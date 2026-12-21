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

struct Waits;

impl gas_core::world::Ability for Waits {
    fn activate(&self, _: &mut gas_core::world::AbilityCx<'_>) -> gas_core::world::Flow {
        gas_core::world::Flow::Waiting
    }
}

/// Keeps the receipt of every commit it hears, as a game that shows costs would.
#[derive(Default)]
struct Receipts(std::cell::RefCell<Vec<Rc<gas_core::world::CommitResult>>>);

impl Listener for Receipts {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::AbilityCommitted { result, .. } = notice {
            let mut kept = self.0.borrow_mut();
            kept.clear();
            kept.push(Rc::clone(result));
        }
    }
}

/// What a paid activation allocates, by operation, after one warm round. The numbers are
/// written to `artifacts/retest/gas-perf/allocations.txt`; each operation also has to do what
/// it is for, so that a path which quietly stops paying cannot look cheap.
#[test]
fn what_an_ability_with_a_cost_allocates_is_recorded() -> Result<(), Unbuilt> {
    use gas_core::world::{Cost, CostMode, GrantOptions};
    const HEALTH: AttributeId = AttributeId::new(0);
    let (mut world, actor) = ticking()?;
    let mut made = gas_core::world::AbilityDefinition::new(Rc::new(|| {
        Some(Box::new(Waits) as Box<dyn gas_core::world::Ability>)
    }));
    made.costs = vec![Cost {
        mode: CostMode::Absolute,
        target: HEALTH,
        reference: None,
        amount: Scalable::flat(10.0),
    }];
    let handle = world
        .grant(actor, &Rc::new(made), GrantOptions::default())
        .map_err(|_| Unbuilt::World)?;
    let receipts = Rc::new(Receipts::default());
    world.listen(actor, receipts.clone());
    let balance = |world: &World| world.attributes(actor).and_then(|set| set.current(HEALTH));
    let mut lines = Vec::new();
    let mut note = |name: &str, used: allocation_counter::AllocationInfo| {
        lines.push(
            [
                name,
                " allocations=",
                &used.count_total.to_string(),
                " bytes=",
                &used.bytes_total.to_string(),
            ]
            .concat(),
        );
    };
    // One full round warms the storage; the numbers are of the second.
    for round in 0..2 {
        let at = balance(&world);
        let mut checked = None;
        let used = measure(|| checked = Some(world.check_cost(handle).status.is_ok()));
        assert_eq!(checked, Some(true));
        if round == 1 {
            note("validate", used);
        }
        let mut started = None;
        let used = measure(|| started = Some(world.try_activate(handle, Default::default())));
        assert!(started.is_some_and(|result| result.is_ok()));
        if round == 1 {
            note("activate_accepted", used);
        }
        let mut committed = None;
        let used = measure(|| committed = Some(world.commit_ability(handle)));
        assert!(
            committed.is_some_and(|result| result.status == gas_core::world::CommitStatus::Success)
        );
        assert_eq!(balance(&world), at.map(|value| value - 10.0));
        assert_eq!(receipts.0.borrow().len(), 1);
        if round == 1 {
            note("commit_with_receipt_kept", used);
        }
        world.end_ability(handle, true);
        // Money goes back outside the measured stretch, and one more round shows a refusal.
        let left = match balance(&world) {
            Some(value) => value,
            None => return Err(Unbuilt::World),
        };
        let low = world.apply(actor, None, &Rc::new(sink(-left)), 1.0);
        assert!(low.is_ok());
        let mut refused = None;
        let used = measure(|| refused = Some(world.try_activate(handle, Default::default())));
        assert!(refused.is_some_and(|result| result.is_err()));
        if round == 1 {
            note("activate_refused_for_balance", used);
        }
        world.apply(actor, None, &Rc::new(sink(1_000.0)), 1.0);
    }
    let root = std::path::Path::new("../../artifacts/retest/gas-perf");
    std::fs::create_dir_all(root).map_err(|_| Unbuilt::World)?;
    std::fs::write(root.join("allocations.txt"), lines.join("\n") + "\n")
        .map_err(|_| Unbuilt::World)?;
    Ok(())
}

/// An instant effect that moves the health by `amount`.
fn sink(amount: f64) -> EffectDefinition {
    let mut made = EffectDefinition::new(DurationPolicy::Instant);
    made.modifiers = vec![Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: AttributeId::new(0),
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(amount)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }];
    made
}
