//! Gameplay operations on warmed storage must not touch the heap.

#[path = "allocations/costs.rs"]
mod costs;
#[path = "allocations/dispatch.rs"]
mod dispatch;
#[path = "allocations/effects.rs"]
mod effects;
#[path = "allocations/footprint.rs"]
mod footprint;
#[path = "allocations/kept.rs"]
mod kept;
#[path = "allocations/nested.rs"]
mod nested;
#[path = "allocations/paths.rs"]
mod paths;
#[path = "allocations/scope.rs"]
mod scope;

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

const MARK: &str = "State.Marked";

fn health() -> SetDefinition {
    SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: AttributeId::new(0),
            base: 1_000.0,
            meta: false,
        }],
        rules: Rc::new(Plain(&[])),
    }
}

fn ticking() -> Result<(World, EntityId), Unbuilt> {
    let mut table = TagTable::build(&TagDeclarations::default()).map_err(|_| Unbuilt::Tags)?;
    for name in [MARK, "Event.Strike", "Event.Heard", "Cue.Guard"] {
        table.intern(name).map_err(|_| Unbuilt::Tags)?;
    }
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .map_err(|_| Unbuilt::World)?;
    let actor = world
        .spawn(&EntitySetup {
            sets: vec![health().into()],
            ..EntitySetup::default()
        })
        .map_err(|_| Unbuilt::World)?;
    const HEALTH: AttributeId = AttributeId::new(0);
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

/// Takes what it rolls from the first attribute.
#[derive(Debug)]
struct Grazes;

impl gas_core::effects::ExecutionCalculation for Grazes {
    fn rolls(&self) -> usize {
        1
    }

    fn execute(
        &self,
        context: &gas_core::effects::ExecutionContext<'_>,
        output: &mut gas_core::effects::ExecutionOutput,
    ) {
        for roll in context.rolls {
            output.add(AttributeId::new(0), -roll);
        }
    }
}

#[test]
fn warmed_rolls_on_a_stream_do_not_allocate() -> Result<(), Unbuilt> {
    let table = TagTable::build(&TagDeclarations::default()).map_err(|_| Unbuilt::Tags)?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(gas_core::values::RandomStream::new(7)),
    })
    .map_err(|_| Unbuilt::World)?;
    let actor = world
        .spawn(&EntitySetup {
            sets: vec![health().into()],
            ..EntitySetup::default()
        })
        .map_err(|_| Unbuilt::World)?;
    let mut graze = EffectDefinition::new(DurationPolicy::Infinite);
    graze.period = 0.5;
    graze.executions = vec![Rc::new(Grazes)];
    world.apply(actor, None, &Rc::new(graze), 1.0);
    for _ in 0..4 {
        world.advance(actor, 0.5, None);
    }
    let health = |world: &World| {
        let held = world.attributes(actor);
        held.and_then(|held| held.base(AttributeId::new(0)))
    };
    let (mut kept, before) = (0, health(&world));
    let used = measure(|| {
        for frame in 0..64 {
            world.advance(actor, 0.25, Some(frame));
        }
        // A save reads the state and a load puts it back.
        if let Some(stream) = world.random_stream() {
            kept = stream.state();
            stream.set_state(kept);
        }
    });
    assert_eq!(used.count_total, 0);
    assert!(health(&world) < before);
    assert_ne!(kept, 7);
    Ok(())
}

struct Waits;

impl gas_core::world::Ability for Waits {
    fn activate(&self, _: &mut gas_core::world::AbilityCx<'_>) -> gas_core::world::Flow {
        gas_core::world::Flow::Waiting
    }
}

/// Keeps the receipt of every commit it hears, as a game that shows costs would, and the order of
/// what it hears, in room it already has.
struct Receipts {
    kept: std::cell::RefCell<Vec<Rc<gas_core::world::CommitResult>>>,
    heard: std::cell::RefCell<Vec<&'static str>>,
}

impl Default for Receipts {
    fn default() -> Self {
        Self {
            kept: std::cell::RefCell::new(Vec::with_capacity(1)),
            heard: std::cell::RefCell::new(Vec::with_capacity(64)),
        }
    }
}

impl Receipts {
    /// What was heard since the last call.
    fn take(&self) -> Vec<&'static str> {
        let mut heard = self.heard.borrow_mut();
        let taken = heard.to_vec();
        heard.clear();
        taken
    }
}

impl Listener for Receipts {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        let kind = match notice {
            Notice::AttributeChanged { .. } => "attribute",
            Notice::EffectExecuted { .. } => "executed",
            Notice::ApplicationFinished(_) => "application",
            Notice::Received { .. } => "received",
            Notice::AbilityCommitted { .. } => "committed",
            Notice::AbilityActivated { .. } => "activated",
            Notice::AbilityEnded { .. } => "ended",
            Notice::ActivationFailed { .. } => "activation_failed",
            _ => "other",
        };
        self.heard.borrow_mut().push(kind);
        if let Notice::AbilityCommitted { result, .. } = notice {
            let mut kept = self.kept.borrow_mut();
            kept.clear();
            kept.push(Rc::clone(result));
        }
    }
}

/// The receipt a game kept says what was charged, and stays saying it.
fn is_the_charge_of_ten(receipt: &gas_core::world::CommitResult) -> bool {
    receipt.status == gas_core::world::CommitStatus::Success
        && receipt.cooldowns.is_empty()
        && receipt.cost.as_ref().is_some_and(|cost| {
            cost.entries.len() == 1
                && cost.entries.iter().all(|entry| entry.amount == 10.0)
                && cost.charge.as_ref().is_some_and(|charge| {
                    charge.modifiers.len() == 1
                        && charge.modifiers.iter().all(|modifier| {
                            matches!(&modifier.magnitude, Magnitude::Scalable(by) if by.evaluate(1.0) == -10.0)
                        })
                })
        })
}

/// An ability that waits and costs `amount` of health.
fn paying(amount: f64) -> gas_core::world::AbilityDefinition {
    use gas_core::world::{Cost, CostMode};
    let mut made = gas_core::world::AbilityDefinition::new(Rc::new(|| {
        Some(Box::new(Waits) as Box<dyn gas_core::world::Ability>)
    }));
    made.costs = vec![Cost {
        mode: CostMode::Absolute,
        target: AttributeId::new(0),
        reference: None,
        amount: Scalable::flat(amount),
    }];
    made
}

/// What a paid activation allocates, by operation, before the storage is warm and after. The
/// numbers are written to `artifacts/retest/gas-perf/allocations.txt`; each operation also has
/// to do what it is for, so that a path which quietly stops paying cannot look cheap: balance,
/// receipt, the order of what is heard, and a receipt kept from one commit untouched by the next.
/// Once the storage is warm none of them may touch the heap.
#[test]
fn what_an_ability_with_a_cost_allocates_is_recorded() -> Result<(), Unbuilt> {
    const HEALTH: AttributeId = AttributeId::new(0);
    let (mut world, actor) = ticking()?;
    // An owner with a tag, so that a charge has tags to carry.
    let mark = world.table().find(MARK).ok_or(Unbuilt::Tags)?;
    world.add_tag(actor, mark);
    let made = Rc::new(paying(10.0));
    let mut granted = None;
    let grant = measure(|| granted = Some(world.grant(actor, &made, Default::default())));
    let handle = granted.and_then(Result::ok).ok_or(Unbuilt::World)?;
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
    // Where the room for prices and receipts is made.
    note("grant_cold", grant);
    let mut first_receipt = None;
    // The first round is before the storage is warm, the second after.
    for warmth in ["cold", "warm"] {
        let at = balance(&world);
        receipts.take();
        let mut checked = None;
        let used = measure(|| checked = Some(world.check_cost(handle).status.is_ok()));
        assert_eq!(checked, Some(true));
        note(&["validate_", warmth].concat(), used);
        let mut price = None;
        let used = measure(|| price = Some(world.preview_cost(handle).entries.len()));
        assert_eq!(price, Some(1));
        note(&["preview_", warmth].concat(), used);
        let mut may = None;
        let used = measure(|| may = Some(world.can_activate(handle).is_ok()));
        assert_eq!(may, Some(true));
        note(&["can_activate_", warmth].concat(), used);
        assert_eq!(balance(&world), at);
        assert!(receipts.take().is_empty());
        let mut started = None;
        let used = measure(|| started = Some(world.try_activate(handle, Default::default())));
        assert!(started.is_some_and(|result| result.is_ok()));
        note(&["activate_accepted_", warmth].concat(), used);
        assert_eq!(receipts.take(), ["activated"]);
        let mut committed = None;
        let used = measure(|| committed = Some(world.commit_ability(handle)));
        assert!(committed.as_deref().is_some_and(is_the_charge_of_ten));
        assert_eq!(balance(&world), at.map(|value| value - 10.0));
        assert_eq!(receipts.kept.borrow().len(), 1);
        assert_eq!(
            receipts.take(),
            ["attribute", "received", "application", "committed"]
        );
        note(&["commit_with_receipt_kept_", warmth].concat(), used);
        first_receipt = first_receipt.or(committed);
        world.end_ability(handle, true);
        // The balance goes to zero outside the measured stretches, and the next two are refused.
        let Some(left) = balance(&world) else {
            return Err(Unbuilt::World);
        };
        assert!(world.apply(actor, None, &Rc::new(sink(-left)), 1.0).is_ok());
        receipts.take();
        let mut refused = None;
        let used = measure(|| refused = Some(world.try_activate(handle, Default::default())));
        assert!(refused.is_some_and(|result| result.is_err()));
        note(&["activate_refused_for_balance_", warmth].concat(), used);
        assert_eq!(receipts.take(), ["activation_failed"]);
        // A run that started with money and lost it before paying.
        world.apply(actor, None, &Rc::new(sink(1_000.0)), 1.0);
        assert!(world.try_activate(handle, Default::default()).is_ok());
        world.apply(actor, None, &Rc::new(sink(-1_000.0)), 1.0);
        receipts.take();
        let mut denied = None;
        let used = measure(|| denied = Some(world.commit_ability(handle)));
        assert!(denied.is_some_and(|receipt| {
            receipt.status == gas_core::world::CommitStatus::InsufficientResources
        }));
        assert_eq!(balance(&world), Some(0.0));
        assert_eq!(receipts.take(), ["committed"]);
        note(&["commit_refused_for_balance_", warmth].concat(), used);
        world.end_ability(handle, true);
        world.apply(actor, None, &Rc::new(sink(1_000.0)), 1.0);
        // The same payment with a receipt that nobody keeps once it has been told.
        assert!(world.try_activate(handle, Default::default()).is_ok());
        receipts.take();
        let mut status = None;
        let used = measure(|| status = Some(world.commit_ability(handle).status));
        assert_eq!(status, Some(gas_core::world::CommitStatus::Success));
        note(&["commit_without_retention_", warmth].concat(), used);
        world.end_ability(handle, true);
    }
    assert!(first_receipt.as_deref().is_some_and(is_the_charge_of_ten));
    lines.extend(costs::lines()?);
    let root = std::path::Path::new("../../artifacts/retest/gas-perf");
    std::fs::create_dir_all(root).map_err(|_| Unbuilt::World)?;
    std::fs::write(root.join("allocations.txt"), lines.join("\n") + "\n")
        .map_err(|_| Unbuilt::World)?;
    // A game that boxes the state of its own cost anew at every payment pays that one box.
    let boxes = |line: &&String| {
        line.starts_with("custom_boxed_anew_") && !line.contains("refused_by_check")
    };
    let warm = lines.iter().filter(|line| line.contains("_warm "));
    assert!(
        warm.clone().all(|line| if boxes(&line) {
            line.contains(" allocations=1 ")
        } else {
            line.ends_with(" allocations=0 bytes=0")
        }) && warm.count() == 24,
        "{lines:?}"
    );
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
