//! Choosing the cell: what stands where, whether a place is free, and moving a
//! stack to a cell of another inventory, all or nothing.

use inventory_core::{
    CatalogBuilder, Grid, Inventory, InventoryError, ItemProtoId, ItemPrototype, Mass, Placement,
    Rules, SlotSet, StateSchema,
};
use std::rc::Rc;

fn at(x: u8, y: u8, turned: bool) -> Placement {
    Placement { x, y, turned }
}

/// A 2x1 sword and a potion that stacks, in a bag of 4x2 and one of 2x2.
fn bags() -> Option<(Inventory, Inventory, ItemProtoId, ItemProtoId)> {
    let mut items = CatalogBuilder::new();
    let mut add = |size, max_stack| {
        items.add(ItemPrototype {
            size,
            mass: Mass(1),
            max_stack,
            slots: SlotSet::default(),
            fills: 0,
            state: StateSchema::none(),
        })
    };
    let (sword, potion) = (add((2, 1), 1).ok()?, add((1, 1), 5).ok()?);
    let catalog = items
        .build()
        .with_item_icons(&[(sword, "res://sword.png"), (potion, "")]);
    let catalog = Rc::new(catalog);
    let rules = |width, height| Rules {
        grid: Some(Grid {
            width,
            height,
            may_turn: true,
        }),
        capacity: None,
        max_items: 8,
    };
    let wide = Inventory::new(Rc::clone(&catalog), rules(4, 2))?;
    let small = Inventory::new(catalog, rules(2, 2))?;
    Some((wide, small, sword, potion))
}

#[test]
fn a_cell_tells_its_stack_and_a_place_whether_it_is_free() {
    let run = || -> Option<()> {
        let (mut bag, _, sword, potion) = bags()?;
        let held = bag.add_at(bag.offer(sword, 1)?, at(1, 0, false)).ok()?;
        assert_eq!(bag.item_at(1, 0), Some(held));
        assert_eq!(bag.item_at(2, 0), Some(held));
        assert_eq!(bag.item_at(0, 0), None);
        assert_eq!(bag.item_at(1, 1), None);
        assert_eq!(bag.footprint(held), Some((2, 1)));
        // Its own cells are free to it, and to nothing else.
        assert!(bag.has_room_at(sword, at(2, 0, false), Some(held)));
        assert!(!bag.has_room_at(sword, at(2, 0, false), None));
        assert!(!bag.has_room_at(potion, at(2, 0, false), None));
        assert!(!bag.has_room_at(sword, at(3, 0, false), Some(held)));
        assert!(bag.has_room_at(sword, at(0, 0, true), None));
        assert!(!bag.has_room_at(sword, at(0, 1, true), None));
        assert_eq!(bag.catalog().item_icon(sword), Some("res://sword.png"));
        assert_eq!(bag.catalog().item_icon(potion), None);
        Some(())
    };
    assert!(run().is_some());
}

#[test]
fn a_stack_goes_to_the_chosen_cell_of_another_bag_or_stays() {
    let run = || -> Option<()> {
        let (mut bag, mut other, sword, potion) = bags()?;
        let held = bag.add_at(bag.offer(sword, 1)?, at(0, 0, false)).ok()?;
        other
            .add_at(other.offer(potion, 3)?, at(1, 1, false))
            .ok()?;

        let revisions = (bag.revision(), other.revision());
        for refused in [at(0, 1, false), at(1, 0, false)] {
            assert_eq!(
                bag.transfer_at(held, &mut other, refused),
                Err(InventoryError::NoRoom)
            );
        }
        assert_eq!((bag.revision(), other.revision()), revisions);
        assert_eq!((bag.len(), other.len()), (1, 1));

        let there = bag.transfer_at(held, &mut other, at(0, 0, true)).ok()?;
        assert_eq!((bag.len(), other.len()), (0, 2));
        assert_eq!(other.get(there)?.at, Some(at(0, 0, true)));
        assert_eq!(other.footprint(there), Some((1, 2)));
        assert_eq!(
            bag.transfer_at(held, &mut other, at(0, 0, false)),
            Err(InventoryError::NoSuchItem)
        );
        Some(())
    };
    assert!(run().is_some());
}

#[test]
fn what_is_said_free_is_what_a_move_takes_and_nothing_else() {
    let run = || -> Option<()> {
        let (mut bag, _, sword, potion) = bags()?;
        let held = bag.add_at(bag.offer(sword, 1)?, at(0, 0, false)).ok()?;
        bag.add_at(bag.offer(potion, 1)?, at(2, 1, false)).ok()?;
        for x in 0..5 {
            for y in 0..3 {
                for turned in [false, true] {
                    let place = at(x, y, turned);
                    let said = bag.has_room_at(sword, place, Some(held));
                    let mut tried = bag.clone();
                    assert_eq!(said, tried.move_to(held, place).is_ok(), "{place:?}");
                }
            }
        }
        Some(())
    };
    assert!(run().is_some());
}

#[test]
fn what_is_said_to_merge_is_what_a_merge_does() {
    let run = || -> Option<()> {
        let (mut bag, _, sword, potion) = bags()?;
        let blade = bag.add_at(bag.offer(sword, 1)?, at(0, 0, false)).ok()?;
        let mut odd = bag.offer(potion, 2)?;
        // Past the numbers a potion keeps, what a stack holds does not tell it apart.
        *odd.state.last_mut()? = 9;
        let one = bag.add_at(odd, at(2, 0, false)).ok()?;
        let two = bag.add_at(bag.offer(potion, 4)?, at(3, 0, false)).ok()?;
        let full = bag.add_at(bag.offer(potion, 5)?, at(3, 1, false)).ok()?;
        let all = [blade, one, two, full];
        for from in all {
            for into in all {
                let said = bag.can_merge(from, into);
                let mut tried = bag.clone();
                assert_eq!(said, tried.merge(from, into).is_ok(), "{from:?} {into:?}");
            }
        }
        assert!(bag.can_merge(one, two));
        Some(())
    };
    assert!(run().is_some());
}
