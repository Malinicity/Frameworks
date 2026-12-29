//! A record names its items, so it is taken by content that changed since it was written.

use inventory_core::{
    CatalogBuilder, Grid, Inventory, ItemProtoId, ItemPrototype, LoadError, Mass, Rules, SlotSet,
    StateSchema,
};
use snapshot::{SnapshotError, Writer};
use std::rc::Rc;

/// A test whose steps may find nothing fails when one does.
fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

/// An item of the table: name, side of its square, largest stack and starting state.
type Row = (&'static str, u8, u32, &'static [i64]);

const POTION: Row = ("Potion", 1, 10, &[]);
const SWORD: Row = ("Sword", 1, 1, &[100]);
const SHIELD: Row = ("Shield", 2, 1, &[]);

fn catalog(
    rows: &[Row],
    signature: u64,
    moved: &[(&str, &str)],
) -> Option<Rc<inventory_core::Catalog>> {
    let mut builder = CatalogBuilder::new();
    let mut names = Vec::new();
    for (name, side, max_stack, state) in rows {
        let id = builder
            .add(ItemPrototype {
                size: (*side, *side),
                mass: Mass(10),
                max_stack: *max_stack,
                slots: SlotSet::default(),
                fills: 0,
                state: StateSchema::new(state)?,
            })
            .ok()?;
        names.push((*name, id));
    }
    let catalog = builder.build().with_schema(signature);
    let catalog = catalog.with_item_names(&names).ok()?;
    Some(Rc::new(catalog.with_moved_items(moved)))
}

fn rules(width: u8) -> Rules {
    Rules {
        grid: Some(Grid {
            width,
            height: 2,
            may_turn: false,
        }),
        capacity: None,
        max_items: 8,
    }
}

/// Three potions and a worn-out sword.
fn saved(rows: &[Row]) -> Option<Vec<u8>> {
    let catalog = catalog(rows, 1, &[])?;
    let mut bag = Inventory::new(Rc::clone(&catalog), rules(4))?;
    for (name, count) in [("Potion", 3), ("Sword", 1)] {
        let proto = proto(&catalog, name)?;
        let id = bag.add(bag.offer(proto, count)?).ok()?;
        if name == "Sword" {
            bag.set_state(id, 0, 42).ok()?;
        }
    }
    bag.to_bytes().ok()
}

fn proto(catalog: &inventory_core::Catalog, name: &str) -> Option<ItemProtoId> {
    (0..u32::try_from(catalog.len()).ok()?)
        .map(ItemProtoId)
        .find(|id| catalog.item_name(*id) == Some(name))
}

/// The items by name, with their count, first state number and arena index.
fn held(bag: &Inventory) -> Vec<(String, u32, i64, usize)> {
    bag.iter()
        .map(|(id, item)| {
            let name = bag.catalog().item_name(item.proto).map_or("?", |name| name);
            (name.to_owned(), item.count, item.state[0], id.index())
        })
        .collect()
}

#[test]
fn a_row_added_at_the_front_keeps_every_item() {
    check(|| {
        let bytes = saved(&[POTION, SWORD])?;
        let sharper: Row = ("Sword", 1, 1, &[100, 7]);
        let newer = catalog(&[SHIELD, sharper, POTION], 2, &[])?;
        let bag = Inventory::from_bytes(newer, rules(4), &bytes).ok()?;
        let expected = [("Potion", 3, 0, 0), ("Sword", 1, 42, 1)];
        let expected: Vec<_> = expected
            .iter()
            .map(|(name, count, state, index)| (String::from(*name), *count, *state, *index))
            .collect();
        assert_eq!(held(&bag), expected);
        // The number the item gained since takes its starting value.
        let sword = bag.iter().nth(1)?.1;
        assert_eq!(sword.state[1], 7);
        Some(())
    });
}

#[test]
fn an_item_the_content_lost_refuses_the_whole_record_and_is_listed() {
    check(|| {
        let bytes = saved(&[POTION, SWORD])?;
        let newer = catalog(&[SHIELD], 2, &[])?;
        let refused = Inventory::from_bytes(newer, rules(4), &bytes).err()?;
        let LoadError::Unknown(missing) = &refused else {
            return None;
        };
        assert_eq!(missing, &["item Potion", "item Sword"]);
        assert!(refused.to_string().contains("item Sword"), "{refused}");
        Some(())
    });
}

#[test]
fn moved_rows_rename_and_remove() {
    check(|| {
        let bytes = saved(&[POTION, SWORD])?;
        let blade: Row = ("Blade", 1, 1, &[100]);
        // Renamed twice over two releases, and removed.
        let moved = [("Sword", "Saber"), ("Potion", ""), ("Saber", "Blade")];
        let newer = catalog(&[blade], 2, &moved)?;
        let bag = Inventory::from_bytes(newer, rules(4), &bytes).ok()?;
        assert_eq!(held(&bag), vec![(String::from("Blade"), 1, 42, 1)]);
        Some(())
    });
}

#[test]
fn ranges_are_checked_against_the_content_of_today() {
    check(|| {
        let bytes = saved(&[POTION, SWORD])?;
        let small: Row = ("Potion", 1, 2, &[]);
        let plain: Row = ("Sword", 1, 1, &[]);
        let refused = |rows: &[Row], rules| {
            Inventory::from_bytes(catalog(rows, 2, &[])?, rules, &bytes).err()
        };
        assert_eq!(
            refused(&[small, SWORD], rules(4))?,
            LoadError::Stack {
                item: String::from("Potion"),
                count: 3,
                most: 2
            }
        );
        assert_eq!(
            refused(&[POTION, plain], rules(4))?,
            LoadError::State(String::from("Sword"))
        );
        let light = Rules {
            capacity: Some(Mass(15)),
            ..rules(4)
        };
        assert_eq!(refused(&[POTION, SWORD], light)?, LoadError::TooHeavy);
        let one = Rules {
            max_items: 1,
            ..rules(4)
        };
        assert_eq!(refused(&[POTION, SWORD], one)?, LoadError::TooMany);
        Some(())
    });
}

#[test]
fn an_item_that_changed_size_finds_a_new_place_or_the_record_is_refused() {
    check(|| {
        let bytes = saved(&[POTION, SWORD])?;
        let broad: Row = ("Potion", 2, 10, &[]);
        let newer = catalog(&[broad, SWORD], 2, &[])?;
        let bag = Inventory::from_bytes(Rc::clone(&newer), rules(4), &bytes).ok()?;
        assert_eq!(bag.occupied_cells(), 5);
        assert_eq!(held(&bag).len(), 2);
        let refused = Inventory::from_bytes(newer, rules(2), &bytes).err()?;
        assert!(matches!(refused, LoadError::NoRoom(_)), "{refused:?}");
        Some(())
    });
}

/// The form before names: positions, under the signature of the content.
fn signed_record(signature: u64) -> Option<Vec<u8>> {
    let mut writer = Writer::new(u32::from_le_bytes(*b"INV1"), 2);
    writer.u64(signature);
    writer.u64(9);
    writer.u16(1);
    writer.u16(0);
    writer.u32(1);
    writer.u32(1);
    writer.i64(55);
    writer.bool(true);
    writer.u8(0);
    writer.u8(0);
    writer.bool(false);
    writer.finish().ok()
}

#[test]
fn a_signed_record_is_taken_only_under_its_signature_and_rewritten_by_name() {
    check(|| {
        let old = signed_record(1)?;
        let other = catalog(&[POTION, SWORD], 2, &[])?;
        assert_eq!(
            Inventory::from_bytes(other, rules(4), &old).err()?,
            LoadError::Signature
        );
        let same = catalog(&[POTION, SWORD], 1, &[])?;
        let bag = Inventory::from_bytes(same, rules(4), &old).ok()?;
        assert_eq!(bag.revision(), 9);
        let rewritten = bag.to_bytes().ok()?;
        let newer = catalog(&[SHIELD, SWORD], 2, &[])?;
        let bag = Inventory::from_bytes(newer, rules(4), &rewritten).ok()?;
        assert_eq!(held(&bag), vec![(String::from("Sword"), 1, 55, 0)]);
        Some(())
    });
}

#[test]
fn a_damaged_record_is_refused_and_content_without_names_cannot_save() {
    check(|| {
        let bytes = saved(&[POTION, SWORD])?;
        let same = catalog(&[POTION, SWORD], 1, &[])?;
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            *damaged.get_mut(at)? ^= 0x55;
            let refused = Inventory::from_bytes(Rc::clone(&same), rules(4), &damaged).err()?;
            assert!(matches!(refused, LoadError::Record(_)), "{at} {refused:?}");
            let cut = bytes.get(..at)?;
            assert!(Inventory::from_bytes(Rc::clone(&same), rules(4), cut).is_err());
        }
        let mut builder = CatalogBuilder::new();
        let id = builder
            .add(ItemPrototype {
                size: (1, 1),
                mass: Mass(1),
                max_stack: 1,
                slots: SlotSet::default(),
                fills: 0,
                state: StateSchema::none(),
            })
            .ok()?;
        let mut bag = Inventory::new(Rc::new(builder.build()), rules(4))?;
        // With nothing in it there is nothing to name, and it goes and comes back.
        let empty = bag.to_bytes().ok()?;
        assert!(Inventory::from_bytes(Rc::clone(bag.catalog()), rules(4), &empty).is_ok());
        bag.add(bag.offer(id, 1)?).ok()?;
        assert!(bag.to_bytes().is_err());
        let unread = Inventory::from_bytes(Rc::clone(bag.catalog()), rules(4), &bytes).err()?;
        assert_eq!(unread, LoadError::Unnamed);
        assert_ne!(unread, LoadError::Record(SnapshotError::Damaged));
        Some(())
    });
}

/// A small fixed generator, so that a failure is seen again.
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    *seed >> 33
}

#[test]
fn any_bag_keeps_its_content_across_any_order_of_the_table() {
    check(|| {
        let rows = [POTION, SWORD, SHIELD];
        let mut seed = 7;
        for _ in 0..200 {
            let catalog_a = catalog(&rows, 1, &[])?;
            let mut bag = Inventory::new(Rc::clone(&catalog_a), rules(6))?;
            for _ in 0..next(&mut seed) % 8 {
                let name = rows[usize::try_from(next(&mut seed) % 3).ok()?].0;
                let proto = proto(&catalog_a, name)?;
                let offer = bag.offer(proto, 1)?;
                if next(&mut seed).is_multiple_of(4) {
                    let first = bag.iter().next().map(|(id, _)| id);
                    if let Some(id) = first {
                        bag.remove(id).ok()?;
                    }
                } else {
                    bag.add(offer).ok();
                }
            }
            let mut order = rows;
            order.rotate_left(usize::try_from(next(&mut seed) % 3).ok()?);
            if next(&mut seed).is_multiple_of(2) {
                order.swap(0, 1);
            }
            let bytes = bag.to_bytes().ok()?;
            let back = Inventory::from_bytes(catalog(&order, 2, &[])?, rules(6), &bytes).ok()?;
            assert_eq!(held(&back), held(&bag));
            assert_eq!(
                (back.mass(), back.occupied_cells()),
                (bag.mass(), bag.occupied_cells())
            );
            assert_eq!(back.to_bytes().ok()?, bytes);
        }
        Some(())
    });
}
