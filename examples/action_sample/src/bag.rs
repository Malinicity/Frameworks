//! The hero's bag, used through the engine by name, as a compiled graph uses
//! it: what it takes, refuses, wears, splits, trades and keeps.

use godot::prelude::*;

fn count(answer: &Variant) -> Option<i64> {
    answer.try_to::<i64>().ok()
}

fn yes(answer: &Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

fn item(name: &str) -> Variant {
    StringName::from(name).to_variant()
}

/// What the bag does, in order, as receipts (name, holds).
pub fn bag(bag: Gd<Node>) -> Vec<(&'static str, bool)> {
    let mut bag = bag.upcast::<Object>();
    let mut call = |method: &str, args: &[Variant]| bag.call(method, args);
    let added = call("add_item", &[item("herb"), 5.to_variant()]);
    let herbs = call("count_of", &[item("herb")]);
    let fits = call("can_add_item", &[item("sword"), 1.to_variant()]);
    let sword = call("add_item", &[item("sword"), 1.to_variant()]);
    let at = call("find_item", &[item("sword")]);
    let mass = call("carried_mass", &[]);
    let worn = call(
        "equip_item",
        &[
            at.clone(),
            PackedStringArray::from(["hand".into()]).to_variant(),
        ],
    );
    let hand = call("is_slot_worn", &[item("hand")]);
    let freed = call("unequip_slot", &[item("hand")]);
    let bare = call("is_slot_worn", &[item("hand")]);
    let herb = call("find_item", &[item("herb")]);
    let part = call("split_item", &[herb.clone(), 2.to_variant()]);
    let whole = call("count_of", &[item("herb")]);
    let split = count(&part).is_some_and(|n| n >= 0);
    let merged = call("merge_items", &[part, herb]);
    let trade = call(
        "can_exchange",
        &[item("herb"), 2.to_variant(), item("potion"), 1.to_variant()],
    );
    let traded = call(
        "exchange",
        &[item("herb"), 2.to_variant(), item("potion"), 1.to_variant()],
    );
    let after = call("count_of", &[item("herb")]);
    let potion = call("find_item", &[item("potion")]);
    let drunk = call("consume_item", &[potion]);
    let none = call("count_of", &[item("potion")]);
    let too_many = call("take_items", &[item("herb"), 99.to_variant()]);
    let kept = call("count_of", &[item("herb")]);
    let ore = call("has_item", &[item("ore")]);
    call("add_item", &[item("sword"), 1.to_variant()]);
    let blade = call("find_item", &[item("sword")]);
    let marked = call(
        "set_item_state",
        &[blade.clone(), 0.to_variant(), 50.to_variant()],
    );
    let mark = call("item_state", &[blade, 0.to_variant()]);
    let sorted = call("sort_items", &[]);
    call("take_items", &[item("sword"), 1.to_variant()]);
    let record = call("save_bytes", &[]);
    let taken = call("take_items", &[item("herb"), 1.to_variant()]);
    let restored = call("load_bytes", std::slice::from_ref(&record));
    let back = call("count_of", &[item("herb")]);
    let foreign = call(
        "load_bytes",
        &[PackedByteArray::from([1_u8, 2, 3]).to_variant()],
    );
    let still = call("count_of", &[item("herb")]);
    vec![
        ("bag_takes_items", yes(&added) && count(&herbs) == Some(5)),
        ("bag_knows_what_fits", yes(&fits)),
        (
            "bag_holds_a_sword",
            yes(&sword) && count(&at).is_some_and(|n| n >= 0),
        ),
        (
            "bag_weighs_what_it_holds",
            (mass
                .try_to::<f64>()
                .is_ok_and(|mass| (mass - 4.0).abs() < 1e-6)),
        ),
        ("bag_wears_the_sword", yes(&worn) && yes(&hand)),
        ("bag_takes_it_off", yes(&freed) && !yes(&bare)),
        ("bag_splits_a_stack", count(&whole) == Some(5) && split),
        ("bag_merges_it_back", yes(&merged)),
        ("bag_foresees_a_trade", yes(&trade)),
        ("bag_trades_whole", yes(&traded) && count(&after) == Some(3)),
        (
            "bag_drinks_a_potion",
            yes(&drunk) && count(&none) == Some(0),
        ),
        (
            "bag_refuses_what_it_lacks",
            !yes(&too_many) && count(&kept) == Some(3) && !yes(&ore),
        ),
        (
            "bag_remembers_an_item_state",
            yes(&marked) && count(&mark) == Some(50),
        ),
        ("bag_sorts_itself", yes(&sorted)),
        (
            "bag_keeps_a_record",
            record
                .try_to::<PackedByteArray>()
                .is_ok_and(|bytes| !bytes.is_empty()),
        ),
        (
            "bag_restores_the_record",
            yes(&taken) && yes(&restored) && count(&back) == Some(3),
        ),
        (
            "bag_refuses_a_foreign_record",
            !yes(&foreign) && count(&still) == Some(3),
        ),
    ]
}

/// How the grid places things, read back by index, and a trade between two
/// bags: `bag` holds three herbs, `chest` nothing.
pub fn layout(bag: Gd<Node>, chest: Gd<Node>) -> Vec<(&'static str, bool)> {
    let mut chest = chest.upcast::<Object>();
    let mut other = chest.clone();
    let mut call = |method: &str, args: &[Variant]| chest.call(method, args);
    let first = call("revision", &[]);
    let put = call(
        "add_item_at",
        &[
            item("sword"),
            1.to_variant(),
            0.to_variant(),
            0.to_variant(),
        ],
    );
    let sword = call("find_item", &[item("sword")]);
    let name = call("item_name", std::slice::from_ref(&sword));
    let units = call("item_units", std::slice::from_ref(&sword));
    let cells = call("occupied_cells", &[]);
    let covered = call(
        "add_item_at",
        &[
            item("staff"),
            1.to_variant(),
            0.to_variant(),
            1.to_variant(),
        ],
    );
    let moved = call(
        "move_item",
        &[sword.clone(), 1.to_variant(), 0.to_variant()],
    );
    let beside = call(
        "add_item_at",
        &[
            item("staff"),
            1.to_variant(),
            0.to_variant(),
            0.to_variant(),
        ],
    );
    let turned = call("rotate_item", std::slice::from_ref(&sword));
    let off_grid = call(
        "move_item",
        &[sword.clone(), 5.to_variant(), 3.to_variant()],
    );
    let listed = call("item_index_at", &[0.to_variant()]);
    let none = call("item_index_at", &[9.to_variant()]);
    let second = call("revision", &[]);
    let total = call("occupied_cells", &[]);
    let mut bag = bag.upcast::<Object>();
    let herb = bag.call("find_item", &[item("herb")]);
    let sent = bag.call("transfer_item", &[herb, other.to_variant()]);
    let lost = bag.call("count_of", &[item("herb")]);
    let found = other.call("count_of", &[item("herb")]);
    let nowhere = bag.call("transfer_item", &[99.to_variant(), other.to_variant()]);
    let stack = other.call("find_item", &[item("herb")]);
    let less = other.call("take_from", &[stack, 1.to_variant()]);
    let left = other.call("count_of", &[item("herb")]);
    let gone = other.call("remove_item", std::slice::from_ref(&sword));
    let sword_left = other.call("has_item", &[item("sword")]);
    let gone_twice = other.call("remove_item", &[sword]);
    vec![
        (
            "chest_places_a_sword_at_a_cell",
            yes(&put)
                && name.try_to::<StringName>().is_ok_and(|n| n == "sword")
                && count(&units) == Some(1)
                && count(&cells) == Some(3),
        ),
        ("chest_refuses_a_cell_that_is_taken", !yes(&covered)),
        ("chest_moves_an_item", yes(&moved) && yes(&beside)),
        (
            "chest_turns_an_item_and_refuses_the_edge",
            yes(&turned) && !yes(&off_grid) && count(&total) == Some(5),
        ),
        (
            "chest_lists_items_by_position",
            count(&listed).is_some_and(|at| at >= 0) && count(&none) == Some(-1),
        ),
        (
            "chest_counts_every_change",
            count(&second) > count(&first) && count(&first).is_some(),
        ),
        (
            "bag_hands_over_a_stack",
            yes(&sent) && count(&lost) == Some(0) && count(&found) == Some(3),
        ),
        ("bag_refuses_an_item_it_lacks_to_hand_over", !yes(&nowhere)),
        (
            "chest_gives_up_units_and_items",
            yes(&less)
                && count(&left) == Some(2)
                && yes(&gone)
                && !yes(&sword_left)
                && !yes(&gone_twice),
        ),
    ]
}
