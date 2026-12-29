//! Bags of several definitions: changing from one to another keeps everything held or
//! changes nothing, and a saved record says which one the bag was changed to.

use inventory_core::{
    BagId, Catalog, CatalogBuilder, Grid, Inventory, InventoryError, ItemProtoId, ItemPrototype,
    LoadError, Mass, Placement, Rules, SlotSet, StateSchema,
};
use snapshot::{SnapshotError, Writer};
use std::rc::Rc;

type Outcome = Result<(), &'static str>;
/// The number of an item, its prototype and its place.
type Held = (usize, u32, Option<(u8, u8, bool)>);

const GEM: ItemProtoId = ItemProtoId(0);
const SPEAR: ItemProtoId = ItemProtoId(1);

const POUCH: BagId = BagId(0);
const PACK: BagId = BagId(1);
const TUBE: BagId = BagId(2);
const PURSE: BagId = BagId(3);

fn rules(width: u8, height: u8, capacity: Option<u32>, max_items: u16) -> Rules {
    Rules {
        grid: Some(Grid {
            width,
            height,
            may_turn: true,
        }),
        capacity: capacity.map(Mass),
        max_items,
    }
}

/// A gem of one cell and a spear of three, in the bags `rows` name.
fn catalog(rows: &[(&str, Rules)]) -> Option<Catalog> {
    let mut items = CatalogBuilder::new();
    for size in [(1, 1), (1, 3)] {
        items
            .add(ItemPrototype {
                size,
                mass: Mass(10),
                max_stack: 1,
                slots: SlotSet::default(),
                fills: 0,
                state: StateSchema::none(),
            })
            .ok()?;
    }
    let catalog = items.build();
    let named = catalog.with_item_names(&[("gem", GEM), ("spear", SPEAR)]);
    named.ok()?.with_bags(rows).ok()
}

fn bags() -> [(&'static str, Rules); 4] {
    [
        ("pouch", rules(4, 4, None, 8)),
        ("pack", rules(8, 4, None, 16)),
        ("tube", rules(3, 2, None, 8)),
        ("purse", rules(4, 4, Some(15), 2)),
    ]
}

fn pouch() -> Option<Inventory> {
    Inventory::defined(Rc::new(catalog(&bags())?), POUCH)
}

fn put(bag: &mut Inventory, proto: ItemProtoId, x: u8, y: u8) -> Option<inventory_core::ItemId> {
    let offer = bag.offer(proto, 1)?;
    let at = Placement {
        x,
        y,
        turned: false,
    };
    bag.add_at(offer, at).ok()
}

/// Where each item is: its number, prototype and place.
fn held(bag: &Inventory) -> Vec<Held> {
    let place = |at: Placement| (at.x, at.y, at.turned);
    bag.iter()
        .map(|(id, item)| (id.index(), item.proto.0, item.at.map(place)))
        .collect()
}

#[test]
fn a_bigger_bag_keeps_every_item_where_it_is() -> Outcome {
    let mut bag = pouch().ok_or("no bag")?;
    put(&mut bag, GEM, 3, 3);
    put(&mut bag, SPEAR, 0, 0);
    let before = held(&bag);
    let revision = bag.revision();
    assert_eq!(bag.redefine(PACK), Ok(()));
    assert_eq!(bag.definition(), Some(PACK));
    assert_eq!(held(&bag), before);
    assert_eq!(bag.revision(), revision + 1);
    assert_eq!(bag.redefine(PACK), Ok(()));
    assert_eq!(bag.revision(), revision + 1, "nothing changed");
    assert!(
        put(&mut bag, GEM, 7, 3).is_some(),
        "the new cells are there"
    );
    Ok(())
}

#[test]
fn what_no_longer_has_its_cell_is_placed_again_and_keeps_its_identity() -> Outcome {
    let mut bag = pouch().ok_or("no bag")?;
    let spear = put(&mut bag, SPEAR, 0, 0);
    let gem = put(&mut bag, GEM, 3, 3);
    // Three by two: the spear can only lie turned.
    assert_eq!(bag.redefine(TUBE), Ok(()));
    let at = |id| bag.get(id).and_then(|item| item.at);
    assert_eq!(spear.and_then(at).map(|at| at.turned), Some(true));
    assert!(gem.and_then(at).is_some_and(|at| at.x < 3 && at.y < 2));
    assert_eq!(bag.occupied_cells(), 4);
    Ok(())
}

#[test]
fn a_bag_that_cannot_hold_everything_is_refused_and_nothing_changes() -> Outcome {
    let mut bag = pouch().ok_or("no bag")?;
    put(&mut bag, SPEAR, 0, 0);
    put(&mut bag, SPEAR, 1, 0);
    let third = put(&mut bag, SPEAR, 2, 0);
    let refused = |bag: &mut Inventory, to, why| {
        let before = (held(bag), bag.revision(), bag.definition(), *bag.rules());
        assert_eq!(bag.redefine(to), Err(why));
        let after = (held(bag), bag.revision(), bag.definition(), *bag.rules());
        assert_eq!(before, after);
    };
    refused(&mut bag, TUBE, InventoryError::NoRoom);
    refused(&mut bag, PURSE, InventoryError::Full);
    refused(&mut bag, BagId(9), InventoryError::NoSuchDefinition);
    assert!(third.is_some_and(|id| bag.remove(id).is_ok()));
    refused(&mut bag, PURSE, InventoryError::TooHeavy);
    Ok(())
}

#[test]
fn items_numbered_past_a_smaller_limit_take_free_numbers_and_removed_ones_stay_gone() -> Outcome {
    let mut bag = pouch().ok_or("no bag")?;
    let first: Vec<_> = (0..4).filter_map(|x| put(&mut bag, GEM, x, 0)).collect();
    for id in first.iter().take(3) {
        assert!(bag.remove(*id).is_ok());
    }
    let light = bags().map(|(name, mut rules)| {
        rules.capacity = None;
        (name, rules)
    });
    let saved = written(&bag)?;
    let catalog = catalog(&light).ok_or("no catalog")?;
    let read = Inventory::from_bytes(Rc::new(catalog), light[0].1, &saved);
    let mut bag = read.map_err(|_| "not loaded")?;
    assert_eq!(bag.redefine(PURSE), Ok(()));
    let numbers: Vec<usize> = bag.iter().map(|(id, _)| id.index()).collect();
    assert_eq!(numbers, [0]);
    assert_eq!(bag.len(), 1);
    assert!(put(&mut bag, GEM, 1, 0).is_some());
    assert!(put(&mut bag, GEM, 2, 0).is_none(), "two is the limit");
    assert_eq!(bag.redefine(POUCH), Ok(()));
    assert!((0..6).all(|at| put(&mut bag, GEM, at % 4, 1 + at / 4).is_some()));
    assert_eq!(bag.len(), 8);
    Ok(())
}

fn written(bag: &Inventory) -> Result<Vec<u8>, &'static str> {
    bag.to_bytes().map_err(|_| "not written")
}

fn read(rows: &[(&str, Rules)], bytes: &[u8]) -> Result<Inventory, LoadError> {
    let catalog = catalog(rows).ok_or(SnapshotError::Invalid)?;
    let first = rows.first().ok_or(SnapshotError::Invalid)?.1;
    Inventory::from_bytes(Rc::new(catalog), first, bytes)
}

#[test]
fn a_record_names_the_bag_it_was_changed_to() -> Outcome {
    let mut bag = pouch().ok_or("no bag")?;
    assert_eq!(bag.redefine(PACK), Ok(()));
    put(&mut bag, GEM, 7, 3);
    let saved = written(&bag)?;
    // Into the first bag of the content, which is smaller: the record brings the bigger one.
    let loaded = read(&bags(), &saved);
    let loaded = loaded.map(|bag| (bag.definition(), held(&bag)));
    assert_eq!(loaded, Ok((Some(PACK), held(&bag))));

    // What the content says about it today is what is loaded.
    let mut grown = bags();
    grown[1].1 = rules(8, 6, None, 20);
    let loaded = read(&grown, &saved).map(|bag| *bag.rules());
    assert_eq!(loaded, Ok(grown[1].1));
    Ok(())
}

#[test]
fn a_bag_that_was_never_changed_follows_what_it_is_made_as_today() -> Outcome {
    let mut bag = pouch().ok_or("no bag")?;
    put(&mut bag, GEM, 0, 0);
    let saved = written(&bag)?;
    let mut grown = bags();
    grown[0] = ("satchel", rules(5, 5, None, 9));
    let loaded = read(&grown, &saved).map(|bag| (bag.definition(), *bag.rules()));
    assert_eq!(loaded, Ok((None, grown[0].1)));
    Ok(())
}

#[test]
fn a_bag_that_was_renamed_or_removed_is_followed_by_the_moved_rows() -> Outcome {
    let mut bag = pouch().ok_or("no bag")?;
    assert_eq!(bag.redefine(PACK), Ok(()));
    put(&mut bag, GEM, 0, 0);
    let saved = written(&bag)?;
    let mut renamed = bags();
    renamed[1].0 = "rucksack";
    let lost = read(&renamed, &saved).map(|bag| bag.definition());
    let unknown = LoadError::Unknown(vec!["bag pack".to_owned()]);
    assert_eq!(lost, Err(unknown));

    let through = |new: &str| {
        let catalog = catalog(&renamed).map(|held| held.with_moved_bags(&[("pack", new)]));
        let catalog = Rc::new(catalog?);
        let made = Inventory::defined(Rc::clone(&catalog), POUCH)?;
        let read = Inventory::from_bytes(catalog, *made.rules(), &saved);
        Some(read.map(|bag| *bag.rules()))
    };
    assert_eq!(through("rucksack"), Some(Ok(renamed[1].1)));
    // Removed: the items stay in the bag the record is read into.
    assert_eq!(through(""), Some(Ok(renamed[0].1)));
    Ok(())
}

/// The record of the form before bags were named: items by name after the revision.
#[test]
fn a_record_from_before_bags_were_named_is_read_as_the_bag_is_made() -> Outcome {
    let mut writer = Writer::new(u32::from_le_bytes(*b"INV1"), 3);
    writer.u64(7);
    writer.u16(1);
    writer.u16(0);
    assert_eq!(writer.bytes(b"gem"), Ok(()));
    writer.u32(1);
    writer.u8(0);
    writer.bool(false);
    let saved = writer.finish().map_err(|_| "not written")?;
    let loaded = read(&bags(), &saved).map(|bag| (bag.revision(), held(&bag)));
    assert_eq!(loaded, Ok((7, vec![(0, 0, Some((0, 0, false)))])));
    Ok(())
}
