//! The bags through the engine: transfers and re-entry (8.11), and a bag that goes while its
//! owner stays (8.8).

use super::{count, counter, made, make, name, size, yes};
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// A bag handed to itself, and one handed to another while a listener reads the source (8.11).
pub(super) fn transfers(bag: Gd<Node>, chest: Gd<Node>) -> Vec<(&'static str, bool)> {
    let (mut bag, mut chest) = (bag.upcast::<Object>(), chest.upcast::<Object>());
    let herb = || name("herb");
    chest.call("add_item", &[herb(), 2.to_variant()]);
    let at = chest.call("find_item", &[herb()]);
    let (here, held) = (
        count(&chest.call("count_of", &[herb()])),
        count(&bag.call("count_of", &[herb()])),
    );
    let own = chest.to_variant();
    let same = chest.call("transfer_item", &[at.clone(), own]);
    let intact = count(&chest.call("count_of", &[herb()]));
    let (told, read) = (Rc::new(Cell::new(0_u32)), Rc::new(Cell::new(None::<i64>)));
    let (hear, look) = (Rc::clone(&told), Rc::clone(&read));
    let mut source = chest.clone();
    let listener = Callable::from_fn("hear_items", move |_| {
        hear.set(hear.get() + 1);
        // Asking the source while it announces: it must not still be borrowed.
        look.set(count(&source.call("count_of", &[name("herb")])));
    });
    bag.connect("items_changed", &listener);
    let stale = at.clone();
    let moved = chest.call("transfer_item", &[at, bag.to_variant()]);
    bag.disconnect("items_changed", &listener);
    let arrived = count(&bag.call("count_of", &[herb()]));
    let gone = count(&chest.call("count_of", &[herb()]));
    let again = chest.call("transfer_item", &[stale, bag.to_variant()]);
    let landed = bag.call("find_item", &[herb()]);
    bag.call("remove_item", &[landed]);
    vec![
        (
            "a_bag_refuses_to_be_handed_to_itself",
            !yes(&same) && intact == here,
        ),
        (
            "a_transfer_announces_with_no_borrow_held",
            yes(&moved) && told.get() >= 1 && read.get() == Some(0),
        ),
        (
            "a_transfer_moves_the_stack_whole",
            gone.zip(arrived).map(|(out, inn)| out + inn)
                == here.zip(held).map(|(out, inn)| out + inn)
                && arrived > held,
        ),
        ("a_position_that_was_emptied_has_nothing", !yes(&again)),
    ]
}

/// Takes out the first item made from `item`.
fn remove(bag: &mut Gd<Object>, item: &str) {
    let at = bag.call("find_item", &[name(item)]);
    bag.call("remove_item", &[at]);
}

/// A full target, a listener that changes the source while it is told, and a position that
/// empties and is taken by another item while a consumer remembers it (8.11).
pub(super) fn positions(foe: Gd<Node>) -> Vec<(&'static str, bool)> {
    made(positions_probe(foe), "bags_can_be_made")
}

fn positions_probe(foe: Gd<Node>) -> Option<Vec<(&'static str, bool)>> {
    let mut parent = foe.get_parent()?;
    let (source, target) = (make("ItemBag")?, make("ItemBag")?);
    parent.add_child(&source);
    parent.add_child(&target);
    let (mut from, mut to) = (
        source.clone().upcast::<Object>(),
        target.clone().upcast::<Object>(),
    );
    let sword = || name("sword");
    // One sword is as much weight as a bag takes: the second does not fit.
    from.call("add_item", &[sword(), 1.to_variant()]);
    to.call("add_item", &[sword(), 1.to_variant()]);
    let at = from.call("find_item", &[sword()]);
    let (told, listener) = counter("hear_full");
    to.connect("items_changed", &listener);
    let refused = !yes(&from.call("transfer_item", &[at, to.to_variant()]));
    to.disconnect("items_changed", &listener);
    let both_kept = count(&from.call("count_of", &[sword()])) == Some(1)
        && count(&to.call("count_of", &[sword()])) == Some(1)
        && told.get() == 0;

    // A listener of the target writes into the source while the transfer is told.
    remove(&mut from, "sword");
    from.call("add_item", &[name("herb"), 1.to_variant()]);
    let mut again = from.clone();
    let listener = Callable::from_fn("write_back", move |_| {
        again.call("add_item", &[name("ore"), 1.to_variant()]);
    });
    to.connect("items_changed", &listener);
    let at = from.call("find_item", &[name("herb")]);
    let moved = yes(&from.call("transfer_item", &[at, to.to_variant()]));
    to.disconnect("items_changed", &listener);
    let written = count(&from.call("count_of", &[name("ore")])) == Some(1);

    // A consumer keeps a position and forgets it when the bag changes: what takes the place is
    // not acted on by the old choice.
    remove(&mut from, "ore");
    from.call("add_item", &[name("herb"), 1.to_variant()]);
    let chosen = count(&from.call("find_item", &[name("herb")]));
    let selection = Rc::new(Cell::new(chosen));
    let forget = Rc::clone(&selection);
    let listener = Callable::from_fn("forget_choice", move |_| forget.set(None));
    from.connect("items_changed", &listener);
    remove(&mut from, "herb");
    from.call("add_item", &[sword(), 1.to_variant()]);
    from.disconnect("items_changed", &listener);
    let reused = count(&from.call("find_item", &[sword()])) == chosen;
    if let Some(at) = selection.get() {
        from.call("remove_item", &[at.to_variant()]);
    }
    let spared = count(&from.call("count_of", &[sword()])) == Some(1);
    source.free();
    target.free();
    Some(vec![
        ("a_full_bag_refuses_a_transfer_whole", refused && both_kept),
        (
            "a_listener_may_change_the_source_of_a_transfer",
            moved && written,
        ),
        (
            "a_reused_position_is_not_reached_by_an_old_choice",
            reused && spared,
        ),
    ])
}

/// A listener that asks the bag what it wears, while the bag tells that it changed because
/// something was worn or taken off (8.11).
pub(super) fn wearing(bag: Gd<Node>) -> Vec<(&'static str, bool)> {
    let mut bag = bag.upcast::<Object>();
    let asked = Rc::new(Cell::new(0_u32));
    let count_asks = Rc::clone(&asked);
    let mut itself = bag.clone();
    let listener = Callable::from_fn("hear_wear", move |_| {
        itself.call("is_slot_worn", &[name("hand")]);
        count_asks.set(count_asks.get() + 1);
    });
    bag.call("add_item", &[name("sword"), 1.to_variant()]);
    let at = bag.call("find_item", &[name("sword")]);
    bag.connect("items_changed", &listener);
    let hands = PackedStringArray::from(["hand".into()]).to_variant();
    let worn = bag.call("equip_item", &[at.clone(), hands]);
    let freed = bag.call("unequip_slot", &[name("hand")]);
    bag.disconnect("items_changed", &listener);
    bag.call("remove_item", &[at]);
    vec![(
        "a_bag_can_be_asked_while_it_tells_of_what_is_worn",
        yes(&worn) && yes(&freed) && asked.get() >= 2,
    )]
}

/// What an actor shows of what it wears: the tag and the attribute the sword brings and the
/// grants of the ability the staff brings.
pub(super) fn brought(actor: &mut Gd<Object>) -> (bool, Option<f64>, Option<usize>) {
    (
        yes(&actor.call("has_tag", &[name("Gear.Shiny")])),
        actor
            .call("get_attribute", &[name("Mana")])
            .try_to::<f64>()
            .ok(),
        size(&actor.call("ability_grants", &[name("Strike")])),
    )
}

pub(super) fn wear(bag: &mut Gd<Object>, item: &str) -> bool {
    bag.call("add_item", &[name(item), 1.to_variant()]);
    let at = bag.call("find_item", &[name(item)]);
    let hands = PackedStringArray::from(["hand".into()]).to_variant();
    yes(&bag.call("equip_item", &[at, hands]))
}

/// A bag freed while its owner lives on takes what it brought, a saved bag brings it back once,
/// and a record of another kind is refused (8.8).
pub(super) fn leaving(foe: Gd<Node>) -> Vec<(&'static str, bool)> {
    made(leaving_probe(foe), "freed_bags_can_be_made")
}

fn leaving_probe(foe: Gd<Node>) -> Option<Vec<(&'static str, bool)>> {
    let mut parent = foe.get_parent()?;
    let mut actor = foe.upcast::<Object>();
    let bare = brought(&mut actor);
    let first = make("ItemBag")?;
    parent.add_child(&first);
    let mut held = first.clone().upcast::<Object>();
    let sword = wear(&mut held, "sword");
    let worn = brought(&mut actor);
    let saved = held.call("save_bytes", &[]);
    first.free();
    let after_sword = brought(&mut actor);

    let second = make("ItemBag")?;
    parent.add_child(&second);
    let mut held = second.clone().upcast::<Object>();
    let loaded = yes(&held.call("load_bytes", std::slice::from_ref(&saved)));
    let twice = yes(&held.call("load_bytes", std::slice::from_ref(&saved)));
    let restored = brought(&mut actor);
    let old = !yes(&held.call(
        "load_bytes",
        &[PackedByteArray::from([1_u8, 2, 3]).to_variant()],
    ));
    let untouched = brought(&mut actor) == restored;
    second.free();

    actor.call("apply_effect", &[name("Blessing"), 1.0.to_variant()]);
    let blessed = brought(&mut actor);
    let third = make("ItemBag")?;
    parent.add_child(&third);
    let mut held = third.clone().upcast::<Object>();
    let staff = wear(&mut held, "staff");
    let armed = brought(&mut actor);
    third.free();
    let disarmed = brought(&mut actor);
    actor.call("remove_effect", &[name("Blessing")]);
    Some(vec![
        (
            "a_freed_bag_takes_the_tag_and_attribute_it_brought",
            sword && worn.0 && !bare.0 && worn.1 != bare.1 && after_sword == bare,
        ),
        (
            "a_saved_bag_brings_what_was_worn_once",
            loaded && twice && restored == worn,
        ),
        ("a_record_of_another_kind_is_refused", old && untouched),
        (
            "a_freed_bag_takes_the_ability_it_brought",
            staff && armed.2 == blessed.2.map(|held| held + 1) && disarmed == blessed,
        ),
    ])
}
