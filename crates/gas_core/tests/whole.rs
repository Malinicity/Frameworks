//! Whole-number balances: exact however large, written before anyone hears, refused whole.

use gas_core::attributes::{
    AttributeDeclaration, AttributeRules, Attributes, MAX_WHOLE, SetDefinition, SetId, WholeRefusal,
};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, Listener, Notice, SetSetup, World, WorldConfig};
use std::cell::RefCell;
use std::rc::Rc;

const GOLD: AttributeId = AttributeId::new(1);
const CARRIED: AttributeId = AttributeId::new(2);
const POUCH: AttributeId = AttributeId::new(3);
const HALF: AttributeId = AttributeId::new(4);
const RICH: AttributeId = AttributeId::new(5);
const ABSENT: AttributeId = AttributeId::new(9);

/// `CARRIED` may not pass `POUCH`, and `GOLD` stays under a million million.
#[derive(Debug)]
struct Purse;

impl AttributeRules for Purse {
    fn pre_attribute_base_change(&self, id: AttributeId, proposed: f64, _: &Attributes) -> f64 {
        if id == GOLD {
            proposed.min(1e12)
        } else {
            proposed
        }
    }

    fn dependent_upper_bounds(&self) -> &[(AttributeId, AttributeId)] {
        &[(CARRIED, POUCH)]
    }
}

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Default)]
struct Heard(RefCell<Vec<(AttributeId, f64, f64)>>);

impl Listener for Heard {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::AttributeChanged {
            attribute,
            old,
            new,
            ..
        } = notice
        {
            self.0.borrow_mut().push((*attribute, *old, *new));
        }
    }
}

fn purse() -> Option<(World, EntityId, Rc<Heard>)> {
    let table = TagTable::build(&TagDeclarations::default()).ok()?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let declared = |id, base| AttributeDeclaration {
        id,
        base,
        meta: false,
    };
    let set = SetDefinition {
        name: SetId::new(1),
        attributes: vec![
            declared(GOLD, 1_000_000.0),
            declared(CARRIED, 10.0),
            declared(POUCH, 20.0),
            declared(HALF, 0.5),
            declared(RICH, (MAX_WHOLE - 1) as f64),
        ],
        rules: Rc::new(Purse),
    };
    let setup = EntitySetup {
        sets: vec![SetSetup::from(set)],
        ..EntitySetup::default()
    };
    let entity = world.spawn(&setup).ok()?;
    let heard = Rc::new(Heard::default());
    world.listen(entity, Rc::clone(&heard) as Rc<dyn Listener>)?;
    Some((world, entity, heard))
}

fn base(world: &World, entity: EntityId, id: AttributeId) -> Option<(f64, f64)> {
    let held = world.attributes(entity)?;
    held.base(id).zip(held.current(id))
}

#[test]
fn an_ordinary_write_keeps_a_change_of_one_on_a_large_value() -> Result<(), &'static str> {
    let body = || {
        let (mut world, entity, heard) = purse()?;
        world.set_base(entity, GOLD, 999_999.0).ok()?;
        assert_eq!(base(&world, entity, GOLD)?, (999_999.0, 999_999.0));
        assert_eq!(*heard.0.borrow(), [(GOLD, 1_000_000.0, 999_999.0)]);
        Some(())
    };
    body().ok_or("a step found nothing")
}

#[test]
fn one_coin_moves_on_a_large_balance_and_is_told_only_when_published() -> Result<(), &'static str> {
    let body = || {
        let (mut world, entity, heard) = purse()?;
        let staged = world.stage_whole(entity, GOLD, -1).ok()?;
        assert_eq!(base(&world, entity, GOLD)?, (1_000_000.0, 1_000_000.0));
        let written = world.commit_whole(staged).ok()?;
        assert_eq!(base(&world, entity, GOLD)?, (999_999.0, 999_999.0));
        assert!(heard.0.borrow().is_empty());
        world.publish_whole(written);
        assert_eq!(*heard.0.borrow(), [(GOLD, 1_000_000.0, 999_999.0)]);
        // A staged write of a balance that moved since is not written.
        let old = world.stage_whole(entity, GOLD, -1).ok()?;
        let new = world.stage_whole(entity, GOLD, -2).ok()?;
        let written = world.commit_whole(new).ok()?;
        world.publish_whole(written);
        assert!(world.commit_whole(old).is_err());
        assert_eq!(base(&world, entity, GOLD)?.0, 999_997.0);
        Some(())
    };
    body().ok_or("a step found nothing")
}

#[test]
fn what_cannot_be_kept_exactly_is_refused_and_nothing_moves() -> Result<(), &'static str> {
    let body = || {
        let (world, entity, heard) = purse()?;
        let refused = |id, delta| world.stage_whole(entity, id, delta).err();
        assert_eq!(refused(ABSENT, 1), Some(WholeRefusal::NoAttribute));
        assert_eq!(refused(HALF, 1), Some(WholeRefusal::NotWhole));
        assert_eq!(refused(GOLD, -1_000_001), Some(WholeRefusal::Insufficient));
        assert_eq!(refused(RICH, 2), Some(WholeRefusal::Overflow));
        assert_eq!(refused(RICH, i64::MAX), Some(WholeRefusal::Overflow));
        assert!(refused(RICH, 1).is_none());
        // The rule of the set, and the limit another attribute sets.
        assert_eq!(
            refused(GOLD, 1_000_000_000_000),
            Some(WholeRefusal::Limited)
        );
        assert_eq!(refused(CARRIED, 11), Some(WholeRefusal::Limited));
        assert!(refused(CARRIED, 10).is_none());
        assert_eq!(base(&world, entity, GOLD)?.0, 1_000_000.0);
        assert!(heard.0.borrow().is_empty());
        Some(())
    };
    body().ok_or("a step found nothing")
}
