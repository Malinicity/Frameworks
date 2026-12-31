//! Loading an owner and its bag: what a worn item gives is there once.
#![cfg(feature = "gas")]

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::net::Catalog;
use gas_core::tags::{TagDeclarations, TagId, TagQuery, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{Derived, EntitySetup, Limits, World, WorldConfig};
use inventory_core::equipment::{BagError, Equipment, Kit, Kits};
use inventory_core::{
    CatalogBuilder, Grid, Inventory, ItemProtoId, ItemPrototype, LoadError, Mass, Rules, SlotId,
    SlotSet, StateSchema,
};
use snapshot::Writer;
use std::rc::Rc;

const POWER: AttributeId = AttributeId::new(0);
const RING: ItemProtoId = ItemProtoId(0);

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Debug)]
struct Plain;

impl AttributeRules for Plain {}

struct Scene {
    world: World,
    owner: EntityId,
    inventory: Inventory,
    kits: Kits,
    gear: Equipment,
    shiny: TagId,
    attributes: Catalog,
}

/// An owner with a ring in the bag that gives a tag and five points while worn.
fn scene() -> Option<Scene> {
    let mut table = TagTable::build(&TagDeclarations::default()).ok()?;
    let shiny = table.intern("Gear.Shiny").ok()?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: POWER,
            base: 10.0,
            meta: false,
        }],
        rules: Rc::new(Plain),
    };
    let owner = world
        .spawn(&EntitySetup {
            sets: vec![set.into()],
            ..EntitySetup::default()
        })
        .ok()?;
    let finger = SlotSet::of(&[SlotId::new(0)?]);
    let mut items = CatalogBuilder::new();
    items
        .add(ItemPrototype {
            size: (1, 1),
            mass: Mass(1),
            max_stack: 1,
            slots: finger,
            fills: 1,
            state: StateSchema::none(),
        })
        .ok()?;
    let mut bonus = EffectDefinition::new(DurationPolicy::Infinite);
    bonus.modifiers = vec![Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: POWER,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(5.0)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }];
    let mut kits = Kits::new();
    kits.set(
        RING,
        Kit {
            source: Rc::from("ring"),
            requirement: TagQuery::default(),
            tags: vec![shiny],
            abilities: Vec::new(),
            effects: vec![Rc::new(bonus)],
            state_tags: Vec::new(),
            consume: None,
        },
    );
    let rules = Rules {
        grid: Some(Grid {
            width: 4,
            height: 4,
            may_turn: false,
        }),
        capacity: None,
        max_items: 4,
    };
    let items = items.build().with_schema(1);
    let items = items.with_item_names(&[("Ring", RING)]).ok()?;
    let items = items.with_slot_names(&[("Finger", SlotId::new(0)?)]).ok()?;
    let mut inventory = Inventory::new(Rc::new(items), rules)?;
    let offer = inventory.offer(RING, 1)?;
    let ring = inventory.add(offer).ok()?;
    let mut gear = Equipment::new(owner);
    gear.equip(&mut world, &mut inventory, ring, finger, &kits)
        .ok()?;
    let mut attributes = Catalog::default();
    attributes.attribute("Power", POWER).ok()?;
    Some(Scene {
        world,
        owner,
        inventory,
        kits,
        gear,
        shiny,
        attributes,
    })
}

impl Scene {
    fn power(&self) -> Option<f64> {
        self.world.attributes(self.owner)?.current(POWER)
    }

    fn shiny_holds(&self) -> Option<u32> {
        Some(self.world.tags(self.owner)?.count_exact(self.shiny))
    }

    fn take_off(&mut self) -> Option<()> {
        let slot = SlotId::new(0)?;
        self.gear
            .unequip(&mut self.world, &mut self.inventory, slot)
            .ok()?;
        Some(())
    }
}

/// A test whose steps may find nothing fails when one does.
fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

#[test]
fn a_loaded_owner_holds_once_what_it_wears() {
    check(|| {
        let mut scene = scene()?;
        scene.world.set_base(scene.owner, POWER, 12.0).ok()?;
        let bag = scene.gear.save_bag(&scene.inventory).ok()?;
        let mut derived = Derived::default();
        scene.gear.derived(&scene.world, &mut derived);
        let saved = scene.world.save(scene.owner, &scene.attributes, &derived);
        assert!(saved.is_ok(), "{saved:?}");
        // The owner first, which takes off all that was on it, then what it wears.
        let restored = scene
            .world
            .restore(scene.owner, &scene.attributes, &saved.ok()?);
        assert_eq!(restored, Ok(Vec::new()));
        assert_eq!((scene.power()?, scene.shiny_holds()?), (12.0, 0));
        let worn =
            scene
                .gear
                .restore_bag(&mut scene.world, &mut scene.inventory, &scene.kits, &bag);
        assert_eq!(worn, Ok(()));
        assert_eq!((scene.power()?, scene.shiny_holds()?), (17.0, 1));
        scene.take_off()?;
        assert_eq!((scene.power()?, scene.shiny_holds()?), (12.0, 0));
        Some(())
    });
}

#[test]
fn what_was_worn_before_a_reset_takes_nothing_away_after_it() {
    check(|| {
        let mut scene = scene()?;
        scene.world.reset(scene.owner).ok()?;
        // The same tag, put there by someone else in the new life.
        scene.world.add_tag(scene.owner, scene.shiny);
        scene.take_off()?;
        assert_eq!(scene.shiny_holds()?, 1);
        Some(())
    });
}

/// Content that changed since the save: a row before the ring in the items and in the slots.
fn grown(rows: &[&str], signature: u64) -> Option<Inventory> {
    let mut items = CatalogBuilder::new();
    let mut names = Vec::new();
    let finger = SlotId::new(1)?;
    for name in rows {
        let id = items
            .add(ItemPrototype {
                size: (1, 1),
                mass: Mass(1),
                max_stack: 1,
                slots: SlotSet::of(&[finger]),
                fills: 1,
                state: StateSchema::none(),
            })
            .ok()?;
        names.push((*name, id));
    }
    let items = items.build().with_schema(signature);
    let items = items.with_item_names(&names).ok()?;
    let items = items.with_slot_names(&[("Neck", SlotId::new(0)?), ("Finger", finger)]);
    let rules = Rules {
        grid: None,
        capacity: None,
        max_items: 4,
    };
    Inventory::new(Rc::new(items.ok()?), rules)
}

#[test]
fn what_is_worn_is_found_by_the_names_of_its_item_and_slot() {
    check(|| {
        let mut scene = scene()?;
        let bytes = scene.gear.save_bag(&scene.inventory).ok()?;
        scene.gear.detach(&mut scene.world).ok()?;
        let mut newer = grown(&["Gem", "Ring"], 2)?;
        let worn = scene
            .gear
            .restore_bag(&mut scene.world, &mut newer, &Kits::new(), &bytes);
        assert_eq!(worn, Ok(()));
        assert_eq!(
            scene.gear.worn_in(SlotId::new(1)?)?.item.proto,
            ItemProtoId(1)
        );
        let mut without = grown(&["Gem"], 2)?;
        let refused = scene
            .gear
            .restore_bag(&mut scene.world, &mut without, &Kits::new(), &bytes);
        let lost = LoadError::Unknown(vec![String::from("item Ring")]);
        assert_eq!(refused, Err(BagError::Record(lost)));
        // The refusal took nothing off.
        assert!(scene.gear.worn_in(SlotId::new(1)?).is_some());
        Some(())
    });
}

/// The form before names: the ring by row number, in slot number 0.
fn signed_bag(signature: u64) -> Option<Vec<u8>> {
    let mut bag = Writer::new(u32::from_le_bytes(*b"INV1"), 2);
    bag.u64(signature);
    bag.u64(3);
    bag.u16(0);
    let mut writer = Writer::new(u32::from_le_bytes(*b"BAG2"), 2);
    writer.bytes(&bag.finish().ok()?).ok()?;
    writer.u8(1);
    writer.u64(1);
    writer.u32(0);
    writer.u8(0);
    writer.finish().ok()
}

#[test]
fn a_signed_bag_is_taken_under_its_signature_only_and_rewritten_by_name() {
    check(|| {
        let mut scene = scene()?;
        let other = signed_bag(9)?;
        let refused =
            scene
                .gear
                .restore_bag(&mut scene.world, &mut scene.inventory, &scene.kits, &other);
        assert_eq!(refused, Err(BagError::Record(LoadError::Signature)));
        let old = signed_bag(1)?;
        let worn =
            scene
                .gear
                .restore_bag(&mut scene.world, &mut scene.inventory, &scene.kits, &old);
        assert_eq!(worn, Ok(()));
        assert_eq!((scene.power()?, scene.shiny_holds()?), (15.0, 1));
        let rewritten = scene.gear.save_bag(&scene.inventory).ok()?;
        assert_eq!(rewritten.get(8..10), Some(&[3_u8, 0][..]));
        Some(())
    });
}
