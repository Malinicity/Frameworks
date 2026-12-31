//! Wearing and using items against a real `gas_core` world.
#![cfg(feature = "gas")]

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable, SetByCaller};
use gas_core::signals::EventData;
use gas_core::tags::{Operator, TagDeclarations, TagId, TagQuery, TagQueryExpression, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, EntitySetup, Flow, GrantSource, Limits, World,
    WorldConfig,
};
use inventory_core::equipment::{BagError, Consume, EquipError, Equipment, Kit, Kits};
use inventory_core::{
    Catalog, CatalogBuilder, Grid, Inventory, ItemId, ItemProtoId, ItemPrototype, Mass, Rules,
    SlotId, SlotSet, StateSchema,
};
use std::rc::Rc;

const STRENGTH: AttributeId = AttributeId::new(0);
const HEALTH: AttributeId = AttributeId::new(1);
const SWORD: ItemProtoId = ItemProtoId(0);
const GREATAXE: ItemProtoId = ItemProtoId(1);
const POTION: ItemProtoId = ItemProtoId(2);
const AMULET: ItemProtoId = ItemProtoId(3);

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

struct Idle;

impl Ability for Idle {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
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
    trained: TagId,
}

fn hand(number: u8) -> Option<SlotId> {
    SlotId::new(number)
}

fn both_hands() -> Option<SlotSet> {
    Some(SlotSet::of(&[hand(0)?, hand(1)?]))
}

fn catalog() -> Option<Rc<Catalog>> {
    let mut builder = CatalogBuilder::new();
    let wearable = |size, slots, fills, state: &[i64]| -> Option<ItemPrototype> {
        Some(ItemPrototype {
            size,
            mass: Mass(1_000),
            max_stack: 1,
            slots,
            fills,
            state: StateSchema::new(state)?,
        })
    };
    builder
        .add(wearable((1, 3), both_hands()?, 1, &[5])?)
        .ok()?;
    builder.add(wearable((2, 3), both_hands()?, 2, &[])?).ok()?;
    builder
        .add(ItemPrototype {
            size: (1, 1),
            mass: Mass(100),
            max_stack: 5,
            slots: SlotSet::default(),
            fills: 0,
            state: StateSchema::none(),
        })
        .ok()?;
    builder
        .add(wearable((1, 1), SlotSet::of(&[hand(2)?]), 1, &[])?)
        .ok()?;
    let items = [
        ("Sword", SWORD),
        ("Greataxe", GREATAXE),
        ("Potion", POTION),
        ("Amulet", AMULET),
    ];
    let slots = [
        ("MainHand", hand(0)?),
        ("OffHand", hand(1)?),
        ("Neck", hand(2)?),
    ];
    let catalog = builder.build().with_schema(5);
    let catalog = catalog.with_item_names(&items).ok()?;
    Some(Rc::new(catalog.with_slot_names(&slots).ok()?))
}

fn bonus(attribute: AttributeId, magnitude: Magnitude) -> Rc<EffectDefinition> {
    let mut effect = EffectDefinition::new(DurationPolicy::Infinite);
    effect.modifiers = vec![Modifier {
        attribute: AttributeRef {
            set: None,
            attribute,
        },
        operation: ModifierOp::Add,
        magnitude,
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }];
    Rc::new(effect)
}

fn scene(modifier_room: u16) -> Option<Scene> {
    let mut declared = TagDeclarations::default();
    for name in ["Gear.Shiny", "Skill.Trained", "Stat.Power"] {
        declared.add(name).ok()?;
    }
    let mut table = TagTable::build(&declared).ok()?;
    let (shiny, trained, power) = (
        table.intern("Gear.Shiny").ok()?,
        table.intern("Skill.Trained").ok()?,
        table.intern("Stat.Power").ok()?,
    );
    let limits = Limits {
        modifiers: modifier_room,
        ..Limits::default()
    };
    let mut world = World::new(WorldConfig {
        limits,
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let declare = |id, base| AttributeDeclaration {
        id,
        base,
        meta: false,
    };
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![declare(STRENGTH, 10.0), declare(HEALTH, 100.0)],
        rules: Rc::new(Plain),
    };
    let owner = world
        .spawn(&EntitySetup {
            sets: vec![set.into()],
            tags: vec![trained],
            ..EntitySetup::default()
        })
        .ok()?;
    let by_state = Magnitude::SetByCaller(SetByCaller {
        tag: power,
        default: 0.0,
        required: false,
    });
    let requires_training = TagQuery::new(TagQueryExpression {
        operator: Operator::AllOf,
        tags: vec![trained],
        expressions: Vec::new(),
    });
    let kit = |name: &str, requirement, effect: Rc<EffectDefinition>, state_tags| Kit {
        source: Rc::from(name),
        requirement,
        tags: vec![shiny],
        abilities: Vec::new(),
        effects: vec![effect],
        state_tags,
        consume: None,
    };
    let flat = |amount| Magnitude::Scalable(Scalable::flat(amount));
    let mut kits = Kits::new();
    kits.set(
        SWORD,
        kit(
            "sword",
            TagQuery::default(),
            bonus(STRENGTH, by_state),
            vec![power],
        ),
    );
    kits.set(
        GREATAXE,
        kit(
            "greataxe",
            requires_training,
            bonus(STRENGTH, flat(8.0)),
            Vec::new(),
        ),
    );
    kits.set(
        AMULET,
        kit(
            "amulet",
            TagQuery::default(),
            bonus(HEALTH, flat(1.0)),
            Vec::new(),
        ),
    );
    kits.set(
        POTION,
        Kit {
            source: Rc::from("potion"),
            requirement: TagQuery::default(),
            tags: Vec::new(),
            abilities: Vec::new(),
            effects: Vec::new(),
            state_tags: Vec::new(),
            consume: Some(Consume::Effect(bonus(HEALTH, flat(0.0)).clone())),
        },
    );
    let inventory = Inventory::new(
        catalog()?,
        Rules {
            grid: Some(Grid {
                width: 6,
                height: 6,
                may_turn: true,
            }),
            capacity: None,
            max_items: 16,
        },
    )?;
    Some(Scene {
        world,
        owner,
        inventory,
        kits,
        gear: Equipment::new(owner),
        shiny,
        trained,
    })
}

fn strength(scene: &Scene) -> Option<f64> {
    scene.world.attributes(scene.owner)?.current(STRENGTH)
}

fn give(scene: &mut Scene, proto: ItemProtoId) -> Option<ItemId> {
    let offer = scene.inventory.offer(proto, 1)?;
    scene.inventory.add(offer).ok()
}

/// A test whose steps may find nothing fails when one does.
fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

#[test]
fn equip_grants_and_unequip_restores() {
    check(|| {
        let mut scene = scene(512)?;
        let sword = give(&mut scene, SWORD)?;
        let before = strength(&scene)?;
        let main = SlotSet::of(&[hand(0)?]);
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.equip(world, inventory, sword, main, kits).ok()?;
        assert_eq!(strength(&scene)?, 15.0);
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 1);
        assert!(scene.inventory.is_empty());
        assert_eq!(scene.gear.worn_in(hand(0)?)?.item.proto, SWORD);
        let Scene {
            world,
            inventory,
            gear,
            ..
        } = &mut scene;
        gear.unequip(world, inventory, hand(0)?).ok()?;
        assert_eq!(strength(&scene)?, 10.0);
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 0);
        assert_eq!(scene.inventory.count_of(SWORD), 1);
        assert_eq!(strength(&scene)?, before);
        assert!(scene.world.observe(scene.owner)?.effects.is_empty());
        Some(())
    });
}

#[test]
fn equip_refused_leaves_slot_and_world() {
    check(|| {
        // Room for one modifier only: the sword fits, the amulet's effect has nowhere to go.
        let mut scene = scene(1)?;
        let sword = give(&mut scene, SWORD)?;
        let amulet = give(&mut scene, AMULET)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.equip(world, inventory, sword, SlotSet::of(&[hand(0)?]), kits)
            .ok()?;
        let held = scene.inventory.to_bytes().ok()?;
        let seen = scene.world.observe(scene.owner)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        assert_eq!(
            gear.equip(world, inventory, amulet, SlotSet::of(&[hand(2)?]), kits),
            Err(EquipError::NoRoom)
        );
        assert_eq!(scene.inventory.to_bytes().ok()?, held);
        assert!(scene.gear.worn_in(hand(2)?).is_none());
        let now = scene.world.observe(scene.owner)?;
        assert_eq!(
            (now.effects.len(), now.tags.len()),
            (seen.effects.len(), seen.tags.len())
        );
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 1);
        assert_eq!(strength(&scene)?, 15.0);
        Some(())
    });
}

#[test]
fn shared_tag_survives_unequip() {
    check(|| {
        let mut scene = scene(512)?;
        let sword = give(&mut scene, SWORD)?;
        let amulet = give(&mut scene, AMULET)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.equip(world, inventory, sword, SlotSet::of(&[hand(0)?]), kits)
            .ok()?;
        gear.equip(world, inventory, amulet, SlotSet::of(&[hand(2)?]), kits)
            .ok()?;
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 2);
        let Scene {
            world,
            inventory,
            gear,
            ..
        } = &mut scene;
        gear.unequip(world, inventory, hand(0)?).ok()?;
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 1);
        Some(())
    });
}

#[test]
fn two_handed_takes_two_slots_and_a_requirement_is_checked() {
    check(|| {
        let mut scene = scene(512)?;
        let axe = give(&mut scene, GREATAXE)?;
        let sword = give(&mut scene, SWORD)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.equip(world, inventory, axe, both_hands()?, kits)
            .ok()?;
        assert!(gear.worn_in(hand(0)?).is_some() && gear.worn_in(hand(1)?).is_some());
        assert_eq!(strength(&scene)?, 18.0);
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        assert_eq!(
            gear.equip(world, inventory, sword, SlotSet::of(&[hand(1)?]), kits),
            Err(EquipError::SlotTaken)
        );
        let Scene {
            world,
            inventory,
            gear,
            ..
        } = &mut scene;
        gear.unequip(world, inventory, hand(1)?).ok()?;
        assert_eq!(strength(&scene)?, 10.0);
        // Without training the axe is refused and nothing changes.
        let trained = scene.trained;
        scene.world.remove_tag(scene.owner, trained);
        let axe = scene
            .inventory
            .iter()
            .find(|(_, item)| item.proto == GREATAXE)?
            .0;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        assert_eq!(
            gear.equip(world, inventory, axe, both_hands()?, kits),
            Err(EquipError::Requirement)
        );
        assert_eq!(scene.inventory.count_of(GREATAXE), 1);
        Some(())
    });
}

#[test]
fn consume_takes_only_on_acceptance() {
    check(|| {
        let mut scene = scene(512)?;
        let offer = scene.inventory.offer(POTION, 3)?;
        scene.inventory.add_units(offer).ok()?;
        let potion = scene.inventory.iter().next()?.0;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.consume(world, inventory, potion, kits).ok()?;
        assert_eq!(scene.inventory.count_of(POTION), 2);
        // The owner is gone: the core refuses and the stack stays.
        let owner = scene.owner;
        scene.world.dispose(owner).ok()?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        assert!(gear.consume(world, inventory, potion, kits).is_err());
        assert_eq!(scene.inventory.count_of(POTION), 2);
        Some(())
    });
}

/// An item thrown at another: its effect lands there, and it stays in the bag when the
/// target is gone.
#[test]
fn an_item_used_about_another_acts_on_it() {
    check(|| {
        let mut scene = scene(512)?;
        let offer = scene.inventory.offer(POTION, 2)?;
        scene.inventory.add_units(offer).ok()?;
        let potion = scene.inventory.iter().next()?.0;
        let flat = Magnitude::Scalable(Scalable::flat(7.0));
        let consume = Consume::Effect(bonus(STRENGTH, flat));
        let thrown = Kit {
            consume: Some(consume),
            ..scene.kits.get(POTION)?.clone()
        };
        scene.kits.set(POTION, thrown);
        let set = SetDefinition {
            name: SetId::new(0),
            attributes: vec![AttributeDeclaration {
                id: STRENGTH,
                base: 3.0,
                meta: false,
            }],
            rules: Rc::new(Plain),
        };
        let foe = EntitySetup {
            sets: vec![set.into()],
            ..EntitySetup::default()
        };
        let foe = scene.world.spawn(&foe).ok()?;
        let mut event = EventData::new(scene.shiny);
        event.target = Some(foe);
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.consume_about(world, inventory, potion, kits, event.clone())
            .ok()?;
        assert_eq!(world.attributes(foe)?.current(STRENGTH), Some(10.0));
        let owner = scene.owner;
        assert_eq!(scene.world.attributes(owner)?.current(STRENGTH), Some(10.0));
        assert_eq!(scene.inventory.count_of(POTION), 1);
        scene.world.dispose(foe).ok()?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        assert!(
            gear.consume_about(world, inventory, potion, kits, event)
                .is_err()
        );
        assert_eq!(scene.inventory.count_of(POTION), 1);
        Some(())
    });
}

/// Wears the sword and the amulet, and saves the bag with them.
fn dressed(scene: &mut Scene) -> Option<Vec<u8>> {
    let sword = give(scene, SWORD)?;
    let amulet = give(scene, AMULET)?;
    give(scene, POTION)?;
    let Scene {
        world,
        inventory,
        kits,
        gear,
        ..
    } = scene;
    gear.equip(world, inventory, sword, SlotSet::of(&[hand(0)?]), kits)
        .ok()?;
    gear.equip(world, inventory, amulet, SlotSet::of(&[hand(2)?]), kits)
        .ok()?;
    gear.save_bag(inventory).ok()
}

/// The sword is not in the bag, and the record of the bag keeps it worn: on a new owner it
/// brings what it brought before, once.
#[test]
fn a_saved_bag_brings_back_what_was_worn() {
    check(|| {
        let mut scene = scene(512)?;
        let saved = dressed(&mut scene)?;
        let (power, health) = (
            strength(&scene)?,
            scene.world.attributes(scene.owner)?.current(HEALTH)?,
        );
        let mut fresh = self::scene(512)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut fresh;
        gear.restore_bag(world, inventory, kits, &saved).ok()?;
        assert_eq!(strength(&fresh)?, power);
        assert_eq!(
            fresh.world.attributes(fresh.owner)?.current(HEALTH)?,
            health
        );
        assert_eq!(fresh.gear.worn_in(hand(0)?)?.item.proto, SWORD);
        assert_eq!(fresh.inventory.count_of(SWORD), 0);
        assert_eq!(fresh.inventory.count_of(POTION), 1);
        assert_eq!(fresh.world.tags(fresh.owner)?.count(fresh.shiny), 2);
        Some(())
    });
}

/// Loading the same record again over the owner it came from changes nothing: the worn items
/// keep their receipts and nothing is brought twice.
#[test]
fn the_same_record_loaded_twice_brings_nothing_twice() {
    check(|| {
        let mut scene = scene(512)?;
        let saved = dressed(&mut scene)?;
        for _ in 0..2 {
            let Scene {
                world,
                inventory,
                kits,
                gear,
                ..
            } = &mut scene;
            gear.restore_bag(world, inventory, kits, &saved).ok()?;
        }
        assert_eq!(strength(&scene)?, 15.0);
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 2);
        assert_eq!(scene.world.observe(scene.owner)?.effects.len(), 2);
        // What was worn and is not any more goes when an older record is loaded.
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.unequip(world, inventory, hand(2)?).ok()?;
        let lighter = gear.save_bag(inventory).ok()?;
        let amulet = inventory.iter().find(|(_, held)| held.proto == AMULET)?.0;
        gear.equip(world, inventory, amulet, SlotSet::of(&[hand(2)?]), kits)
            .ok()?;
        gear.restore_bag(world, inventory, kits, &lighter).ok()?;
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 1);
        assert_eq!(scene.inventory.count_of(AMULET), 1);
        Some(())
    });
}

/// A record that cannot be put on leaves the bag, the worn items and the entity as they were.
#[test]
fn a_record_that_does_not_fit_changes_nothing() {
    check(|| {
        let mut rich = scene(512)?;
        let saved = dressed(&mut rich)?;
        // The owner has room for one modifier: the sword fits and the amulet does not.
        let mut poor = scene(1)?;
        let before = poor.inventory.to_bytes().ok()?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut poor;
        assert_eq!(
            gear.restore_bag(world, inventory, kits, &saved),
            Err(BagError::Equip(EquipError::RestoreConflict))
        );
        assert_eq!(poor.inventory.to_bytes().ok()?, before);
        assert_eq!(strength(&poor)?, 10.0);
        assert_eq!(poor.world.tags(poor.owner)?.count(poor.shiny), 0);
        assert!(poor.world.observe(poor.owner)?.effects.is_empty());
        // A record cut short, or of the bag alone, is refused before anything is touched.
        let cut = saved.get(..saved.len() - 3)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut poor;
        assert!(gear.restore_bag(world, inventory, kits, cut).is_err());
        let bag_only = inventory.to_bytes().ok()?;
        assert!(gear.restore_bag(world, inventory, kits, &bag_only).is_err());
        Some(())
    });
}

/// A record taken with the item still in the bag, loaded over the owner that wears it now, gives
/// the item back to the bag and takes it off: there is never one in each place.
#[test]
fn a_record_from_before_it_was_worn_takes_it_off() {
    check(|| {
        let mut scene = scene(512)?;
        let sword = give(&mut scene, SWORD)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        let saved = gear.save_bag(inventory).ok()?;
        gear.equip(world, inventory, sword, SlotSet::of(&[hand(0)?]), kits)
            .ok()?;
        for _ in 0..2 {
            gear.restore_bag(world, inventory, kits, &saved).ok()?;
        }
        assert_eq!(scene.inventory.count_of(SWORD), 1);
        assert!(scene.gear.worn_in(hand(0)?).is_none());
        assert_eq!(strength(&scene)?, 10.0);
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 0);
        assert!(scene.world.effects(scene.owner).is_empty());
        Some(())
    });
}

/// What is worn, by its slots and state, and what it brought: abilities by definition and source.
#[derive(Debug, PartialEq)]
struct Look {
    worn: Vec<(u64, u32, i64)>,
    bag: Vec<u8>,
    strength: f64,
    shiny: u32,
    abilities: Vec<(usize, String)>,
    effects: usize,
}

fn look(scene: &Scene) -> Option<Look> {
    let mut worn = Vec::new();
    for slot in 0..3 {
        if let Some(held) = scene.gear.worn_in(hand(slot)?) {
            let state = held.item.state.first().copied()?;
            worn.push((held.slots.bits(), held.item.proto.0, state));
        }
    }
    let abilities = scene
        .world
        .abilities(scene.owner)
        .filter_map(|handle| scene.world.ability(handle))
        .map(|held| {
            let source = match held.source {
                Some(GrantSource::Named(name)) => name.to_string(),
                _ => String::new(),
            };
            (Rc::as_ptr(held.definition) as usize, source)
        })
        .collect();
    Some(Look {
        worn,
        bag: scene.inventory.to_bytes().ok()?,
        strength: strength(scene)?,
        shiny: scene.world.tags(scene.owner)?.count(scene.shiny),
        abilities,
        effects: scene.world.effects(scene.owner).len(),
    })
}

/// A two-handed item, an ability it brings and a bag with no room left survive the round trip,
/// on the owner they came from and on a new one, as many times as the record is loaded.
#[test]
fn a_two_handed_item_and_its_ability_survive_a_full_bag() {
    check(|| {
        let ability = Rc::new(AbilityDefinition::new(Rc::new(|| {
            Some(Box::new(Idle) as Box<dyn Ability>)
        })));
        let dress = |scene: &mut Scene| -> Option<()> {
            let mut kit = scene.kits.get(GREATAXE)?.clone();
            kit.abilities = vec![Rc::clone(&ability)];
            scene.kits.set(GREATAXE, kit);
            Some(())
        };
        let mut scene = scene(512)?;
        dress(&mut scene)?;
        let axe = give(&mut scene, GREATAXE)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.equip(world, inventory, axe, both_hands()?, kits)
            .ok()?;
        // Potions until nothing more fits, so there is no cell for anything.
        while let Some(offer) = scene.inventory.offer(POTION, 1) {
            if scene.inventory.add_units(offer).is_err() {
                break;
            }
        }
        let saved = scene.gear.save_bag(&scene.inventory).ok()?;
        let before = look(&scene)?;
        assert_eq!(before.abilities.len(), 1);
        for _ in 0..2 {
            let Scene {
                world,
                inventory,
                kits,
                gear,
                ..
            } = &mut scene;
            gear.restore_bag(world, inventory, kits, &saved).ok()?;
            assert_eq!(look(&scene)?, before);
        }
        let mut fresh = self::scene(512)?;
        dress(&mut fresh)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut fresh;
        gear.restore_bag(world, inventory, kits, &saved).ok()?;
        assert_eq!(look(&fresh)?, before);
        assert!(fresh.gear.worn_in(hand(1)?).is_some());
        Some(())
    });
}

/// A record that needs the tag of an item it takes off is refused: the requirement is checked
/// over what would be worn at the end, not over what is worn while it is put on.
#[test]
fn a_record_that_needs_what_it_takes_away_is_refused() {
    check(|| {
        let mut donor = scene(512)?;
        let axe = give(&mut donor, GREATAXE)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut donor;
        gear.equip(world, inventory, axe, both_hands()?, kits)
            .ok()?;
        let saved = gear.save_bag(inventory).ok()?;

        // The only training this owner has comes from the amulet it wears.
        let mut scene = scene(512)?;
        let trained = scene.trained;
        scene.world.remove_tag(scene.owner, trained);
        let mut kit = scene.kits.get(AMULET)?.clone();
        kit.tags = vec![trained];
        scene.kits.set(AMULET, kit);
        let amulet = give(&mut scene, AMULET)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.equip(world, inventory, amulet, SlotSet::of(&[hand(2)?]), kits)
            .ok()?;
        let before = look(&scene)?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        assert_eq!(
            gear.restore_bag(world, inventory, kits, &saved),
            Err(BagError::Equip(EquipError::RestoreConflict))
        );
        assert_eq!(look(&scene)?, before);
        assert_eq!(scene.world.tags(scene.owner)?.count(trained), 1);
        Some(())
    });
}

/// An item kept as it was whose contribution is gone meanwhile is brought again, once.
#[test]
fn a_contribution_lost_meanwhile_is_brought_again_by_the_load() {
    check(|| {
        let mut scene = scene(512)?;
        let saved = dressed(&mut scene)?;
        let before = look(&scene)?;
        let handle = scene.world.effects(scene.owner).last()?.handle()?;
        scene.world.remove_effect(handle, None).ok()?;
        let Scene {
            world,
            inventory,
            kits,
            gear,
            ..
        } = &mut scene;
        gear.restore_bag(world, inventory, kits, &saved).ok()?;
        assert_eq!(look(&scene)?, before);
        Some(())
    });
}

/// A bag that goes while its owner stays takes what it brought with it.
#[test]
fn a_detached_bag_takes_what_it_brought_away() {
    check(|| {
        let mut scene = scene(512)?;
        dressed(&mut scene)?;
        scene.gear.detach(&mut scene.world).ok()?;
        assert_eq!(strength(&scene)?, 10.0);
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 0);
        assert!(scene.world.observe(scene.owner)?.effects.is_empty());
        assert!(scene.gear.worn_in(hand(0)?).is_none());
        Some(())
    });
}
