//! The guarantees of an inventory: place, weight, stacks and all-or-nothing.

use allocation_counter::measure;
use inventory_core::{
    CatalogBuilder, Grid, Inventory, InventoryError, ItemProtoId, ItemPrototype, LoadError, Mass,
    Need, Offer, Placement, Rules, SlotSet, StateSchema,
};
use snapshot::SnapshotError;
use std::rc::Rc;

const SWORD: ItemProtoId = ItemProtoId(0);
const POTION: ItemProtoId = ItemProtoId(1);
const RING: ItemProtoId = ItemProtoId(2);
const BOW: ItemProtoId = ItemProtoId(3);

/// Runs a test body whose steps may find nothing, which fails the test.
fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

fn catalog() -> Option<Rc<inventory_core::Catalog>> {
    let mut builder = CatalogBuilder::new();
    let proto = |size, mass, max_stack, state: &[i64]| -> Option<ItemPrototype> {
        Some(ItemPrototype {
            size,
            mass: Mass(mass),
            max_stack,
            slots: SlotSet::default(),
            fills: 0,
            state: StateSchema::new(state)?,
        })
    };
    builder.add(proto((1, 3), 3_500, 1, &[100])?).ok()?;
    builder.add(proto((1, 1), 250, 5, &[])?).ok()?;
    builder.add(proto((1, 1), 10, 1, &[])?).ok()?;
    builder.add(proto((4, 1), 1_000, 1, &[])?).ok()?;
    let names = [
        ("Potion", POTION),
        ("Sword", SWORD),
        ("Bow", BOW),
        ("Ring", RING),
    ];
    let catalog = builder.build().with_schema(5);
    Some(Rc::new(catalog.with_item_names(&names).ok()?))
}

fn grid(width: u8, height: u8, capacity: Option<u32>, max_items: u16) -> Option<Inventory> {
    Inventory::new(
        catalog()?,
        Rules {
            grid: Some(Grid {
                width,
                height,
                may_turn: true,
            }),
            capacity: capacity.map(Mass),
            max_items,
        },
    )
}

fn offer(inventory: &Inventory, proto: ItemProtoId, count: u32) -> Option<Offer> {
    inventory.offer(proto, count)
}

#[test]
fn grid_places_rotates_and_refuses() {
    check(|| {
        let at = |x, y, turned| Placement { x, y, turned };
        let mut bag = grid(4, 3, None, 16)?;
        let bow = bag.add(offer(&bag, BOW, 1)?).ok()?;
        assert_eq!(bag.get(bow)?.at, Some(at(0, 0, false)));
        let sword = bag.add(offer(&bag, SWORD, 1)?).ok()?;
        assert_eq!(bag.get(sword)?.at, Some(at(0, 1, true)));
        assert_eq!(bag.occupied_cells(), 7);
        assert_eq!(bag.rotate(sword), Err(InventoryError::NoRoom));
        let ring = offer(&bag, RING, 1)?;
        assert_eq!(
            bag.add_at(ring, at(0, 1, false)),
            Err(InventoryError::NoRoom)
        );
        bag.move_to(sword, at(1, 2, true)).ok()?;
        assert_eq!(
            bag.move_to(sword, at(2, 1, true)),
            Err(InventoryError::NoRoom)
        );
        assert_eq!(bag.get(sword)?.at, Some(at(1, 2, true)));
        assert_eq!(bag.occupied_cells(), 7);
        bag.remove(bow).ok()?;
        assert_eq!(bag.rotate(sword), Err(InventoryError::NoRoom));
        bag.move_to(sword, at(0, 0, false)).ok()?;
        bag.rotate(sword).ok()?;
        assert_eq!(bag.get(sword)?.at, Some(at(0, 0, true)));
        assert_eq!(bag.occupied_cells(), 3);
        Some(())
    });
}

#[test]
fn mass_is_exact_after_any_sequence() {
    check(|| {
        let mut bag = grid(8, 8, Some(10_000), 64)?;
        let mut ids = Vec::new();
        for _ in 0..30 {
            if let Ok(id) = bag.add(offer(&bag, POTION, 1)?) {
                ids.push(id);
            }
            if let Some(id) = ids.pop() {
                bag.remove(id).ok()?;
            }
            if let Ok(id) = bag.add(offer(&bag, RING, 1)?) {
                ids.push(id);
            }
        }
        let sum: u32 = bag
            .iter()
            .map(|(_, item)| {
                bag.catalog()
                    .get(item.proto)
                    .map_or(0, |proto| proto.mass.0)
                    * item.count
            })
            .sum();
        assert_eq!(bag.mass(), Mass(sum));
        bag.add(offer(&bag, SWORD, 1)?).ok()?;
        assert_eq!(bag.mass().0, sum + 3_500);
        // Something that fits to the thousandth is accepted, one thousandth more is not.
        let mut tight = grid(8, 8, Some(3_750), 8)?;
        tight.add(offer(&tight, SWORD, 1)?).ok()?;
        tight.add(offer(&tight, POTION, 1)?).ok()?;
        assert_eq!(
            tight.add(offer(&tight, RING, 2)?),
            Err(InventoryError::BadCount)
        );
        assert_eq!(
            tight.add(offer(&tight, POTION, 1)?),
            Err(InventoryError::TooHeavy)
        );
        assert_eq!(tight.mass(), Mass(3_750));
        Some(())
    });
}

#[test]
fn stacks_merge_and_split() {
    check(|| {
        let mut bag = grid(4, 4, None, 8)?;
        bag.add_units(offer(&bag, POTION, 7)?).ok()?;
        assert_eq!((bag.len(), bag.count_of(POTION)), (2, 7));
        bag.add_units(offer(&bag, POTION, 4)?).ok()?;
        assert_eq!((bag.len(), bag.count_of(POTION)), (3, 11));
        let counts: Vec<u32> = bag.iter().map(|(_, item)| item.count).collect();
        assert_eq!(counts, vec![5, 5, 1]);
        let first = bag.iter().next()?.0;
        let part = bag.split(first, 2).ok()?;
        assert_eq!((bag.get(first)?.count, bag.get(part)?.count), (3, 2));
        bag.merge(part, first).ok()?;
        assert_eq!(bag.get(first)?.count, 5);
        assert_eq!(bag.count_of(POTION), 11);
        let mut ring_bag = grid(4, 4, None, 8)?;
        let ring = ring_bag.add(offer(&ring_bag, RING, 1)?).ok()?;
        assert_eq!(ring_bag.split(ring, 1), Err(InventoryError::BadCount));
        Some(())
    });
}

#[test]
fn failed_operation_changes_nothing() {
    check(|| {
        let mut bag = grid(2, 2, Some(2_000), 3)?;
        bag.add_units(offer(&bag, POTION, 5)?).ok()?;
        bag.add(offer(&bag, RING, 1)?).ok()?;
        let before = bag.to_bytes().ok()?;
        let refusals = [
            bag.add_units(offer(&bag, POTION, 100)?),
            bag.add_units(offer(&bag, BOW, 1)?),
            bag.add_units(offer(&bag, SWORD, 1)?),
            bag.add(offer(&bag, POTION, 6)?).map(drop),
            bag.add_units(Offer {
                count: 0,
                ..offer(&bag, POTION, 1)?
            }),
        ];
        assert!(refusals.iter().all(Result::is_err));
        let stale = bag.iter().next()?.0;
        bag.remove(stale).ok()?;
        let after_remove = bag.to_bytes().ok()?;
        assert_eq!(bag.remove(stale), Err(InventoryError::NoSuchItem));
        assert_eq!(bag.take(stale, 1), Err(InventoryError::NoSuchItem));
        assert_eq!(bag.to_bytes().ok()?, after_remove);
        assert_ne!(before, after_remove);
        let mut fresh = grid(2, 2, Some(2_000), 3)?;
        fresh.add_units(offer(&fresh, POTION, 5)?).ok()?;
        fresh.add(offer(&fresh, RING, 1)?).ok()?;
        let held = fresh.to_bytes().ok()?;
        assert!(fresh.add_units(offer(&fresh, SWORD, 1)?).is_err());
        assert_eq!(fresh.to_bytes().ok()?, held);
        Some(())
    });
}

#[test]
fn bundle_is_all_or_nothing() {
    check(|| {
        let mut bag = grid(4, 4, Some(5_000), 8)?;
        bag.add_units(offer(&bag, POTION, 8)?).ok()?;
        let before = bag.to_bytes().ok()?;
        let craft = [Need {
            proto: POTION,
            count: 6,
        }];
        let too_much = [Need {
            proto: POTION,
            count: 9,
        }];
        assert_eq!(
            bag.can_exchange(&too_much, &[]),
            Err(InventoryError::NotEnough)
        );
        // The potions go, but the offered pair of swords is too heavy: nothing changes.
        let swords = [offer(&bag, SWORD, 1)?, offer(&bag, SWORD, 1)?];
        assert_eq!(bag.exchange(&craft, &swords), Err(InventoryError::TooHeavy));
        assert_eq!(bag.to_bytes().ok()?, before);
        let one = [offer(&bag, SWORD, 1)?];
        bag.exchange(&craft, &one).ok()?;
        assert_eq!((bag.count_of(POTION), bag.count_of(SWORD)), (2, 1));
        Some(())
    });
}

#[test]
fn space_for_counts_partial_stacks_cells_and_weight() {
    check(|| {
        let mut bag = grid(2, 1, None, 8)?;
        bag.add_units(offer(&bag, POTION, 3)?).ok()?;
        let potion = offer(&bag, POTION, 1)?;
        assert_eq!(bag.space_for(&potion), Ok(2 + 5));
        assert_eq!(bag.occupied_cells(), 1);
        let mut light = grid(8, 8, Some(1_000), 64)?;
        assert_eq!(light.space_for(&offer(&light, POTION, 1)?), Ok(4));
        Some(())
    });
}

#[test]
fn snapshot_round_trip_and_rejects_damage() {
    check(|| {
        let mut bag = grid(6, 4, Some(20_000), 16)?;
        bag.add_units(offer(&bag, POTION, 12)?).ok()?;
        let sword = bag.add(offer(&bag, SWORD, 1)?).ok()?;
        bag.set_state(sword, 0, 42).ok()?;
        bag.add(offer(&bag, BOW, 1)?).ok()?;
        let bytes = bag.to_bytes().ok()?;
        let rules = *bag.rules();
        let back = Inventory::from_bytes(bag.catalog().clone(), rules, &bytes).ok()?;
        assert_eq!(back.to_bytes().ok()?, bytes);
        assert_eq!(
            (back.mass(), back.occupied_cells(), back.revision()),
            (bag.mass(), bag.occupied_cells(), bag.revision())
        );
        let mut damaged = bytes.clone();
        if let Some(byte) = damaged.get_mut(40) {
            *byte ^= 0x55;
        }
        assert_eq!(
            Inventory::from_bytes(bag.catalog().clone(), rules, &damaged).err(),
            Some(LoadError::Record(SnapshotError::Damaged))
        );
        let smaller = Rules {
            capacity: Some(Mass(100)),
            ..rules
        };
        assert_eq!(
            Inventory::from_bytes(bag.catalog().clone(), smaller, &bytes).err(),
            Some(LoadError::TooHeavy)
        );
        Some(())
    });
}

#[test]
fn sort_packs_largest_first_and_keeps_everything() {
    check(|| {
        let mut bag = grid(4, 3, None, 16)?;
        for proto in [BOW, SWORD, RING, POTION, RING] {
            bag.add(offer(&bag, proto, 1)?).ok()?;
        }
        let (mass, held) = (bag.mass(), bag.len());
        bag.sort().ok()?;
        assert_eq!((bag.mass(), bag.len()), (mass, held));
        let first = bag.iter().find(|(_, item)| item.proto == BOW)?.1.at?;
        assert_eq!((first.x, first.y), (0, 0));
        Some(())
    });
}

#[test]
fn warmed_operations_do_not_allocate() {
    check(|| {
        let mut bag = grid(8, 8, Some(50_000), 32)?;
        let potion = offer(&bag, POTION, 3)?;
        let ring = offer(&bag, RING, 1)?;
        bag.add_units(potion).ok()?;
        let mut failures = 0;
        let used = measure(|| {
            for _ in 0..16 {
                failures += u32::from(bag.add_units(potion).is_err());
                let Ok(id) = bag.add(ring) else {
                    failures += 1;
                    continue;
                };
                failures += u32::from(
                    bag.move_to(
                        id,
                        Placement {
                            x: 7,
                            y: 7,
                            turned: false,
                        },
                    )
                    .is_err(),
                );
                failures += u32::from(bag.take(id, 1).is_err());
                let first = bag.iter().next().map(|(id, _)| id);
                if let Some(first) = first {
                    failures += u32::from(bag.take(first, 1).is_err());
                }
            }
        });
        assert_eq!((used.count_total, failures), (0, 0));
        Some(())
    });
}

/// What lends an inventory out works on a copy it keeps for that: taking the
/// content into it, working there and putting it back allocates nothing.
#[test]
fn a_kept_copy_takes_the_content_and_works_without_allocating() {
    check(|| {
        let mut bag = grid(8, 8, Some(50_000), 32)?;
        let potion = offer(&bag, POTION, 3)?;
        let ring = offer(&bag, RING, 1)?;
        bag.add_units(potion).ok()?;
        let mut spare = bag.clone();
        let mut failures = 0;
        let used = measure(|| {
            for _ in 0..16 {
                spare.clone_from(&bag);
                let Ok(id) = spare.add(ring) else {
                    failures += 1;
                    continue;
                };
                failures += u32::from(spare.take(id, 1).is_err());
                failures += u32::from(spare.add_units(potion).is_err());
                std::mem::swap(&mut bag, &mut spare);
            }
        });
        assert_eq!((used.count_total, failures), (0, 0));
        assert_eq!(bag.iter().map(|(_, item)| item.count).sum::<u32>(), 51);
        Some(())
    });
}

/// A weightless item whose stack holds as many units as a count can say, and a bag for it.
fn coins() -> Option<(Inventory, ItemProtoId)> {
    let mut builder = CatalogBuilder::new();
    let coin = builder
        .add(ItemPrototype {
            size: (1, 1),
            mass: Mass(0),
            max_stack: u32::MAX,
            slots: SlotSet::default(),
            fills: 0,
            state: StateSchema::none(),
        })
        .ok()?;
    let rules = Rules {
        grid: None,
        capacity: None,
        max_items: 4,
    };
    Some((Inventory::new(Rc::new(builder.build()), rules)?, coin))
}

#[test]
fn the_count_of_large_stacks_stops_at_the_largest_number() {
    check(|| {
        let (mut bag, coin) = coins()?;
        bag.add(bag.offer(coin, u32::MAX)?).ok()?;
        bag.add(bag.offer(coin, u32::MAX)?).ok()?;
        assert_eq!(bag.count_of(coin), u32::MAX);
        Some(())
    });
}

#[test]
fn the_room_of_large_stacks_stops_at_the_largest_number() {
    check(|| {
        let (mut bag, coin) = coins()?;
        bag.add(bag.offer(coin, 1)?).ok()?;
        bag.add(bag.offer(coin, 1)?).ok()?;
        assert_eq!(bag.space_for(&bag.offer(coin, 1)?), Ok(u32::MAX));
        bag.add_units(bag.offer(coin, 5)?).ok()?;
        assert_eq!((bag.len(), bag.count_of(coin)), (2, 7));
        Some(())
    });
}

/// A save belongs to the content it was made for: the same shape under another signature, or
/// A record names its items, so the signature of the content does not bind it: the names do.
#[test]
fn a_save_is_bound_to_names_and_not_to_the_signature() {
    check(|| {
        let rules = Rules {
            grid: None,
            capacity: None,
            max_items: 4,
        };
        let catalog = catalog()?;
        let mut bag = Inventory::new(Rc::clone(&catalog), rules)?;
        bag.add_units(bag.offer(ItemProtoId(1), 2)?).ok()?;
        let bytes = bag.to_bytes().ok()?;
        let other = Rc::new((*catalog).clone().with_schema(6));
        assert!(Inventory::from_bytes(other, rules, &bytes).is_ok());
        let renamed = (*catalog).clone().with_item_names(&[("Elixir", POTION)]);
        let refused = Inventory::from_bytes(Rc::new(renamed.ok()?), rules, &bytes).err()?;
        assert_eq!(
            refused,
            LoadError::Unknown(vec![String::from("item Potion")])
        );
        Some(())
    });
}
