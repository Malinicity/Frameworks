//! The journal follows the bag its path names as it is now (RT09): one that replaced another
//! at the same path, one the path was moved to and one that came after the journal.

use super::{count, made, make, name, size};
use godot::classes::notify::NodeNotification;
use godot::prelude::*;
use rpg_godot::ItemBag;

fn call(node: &Gd<Node>, method: &str, args: &[Variant]) -> Variant {
    node.clone().upcast::<Object>().call(method, args)
}

fn bag_in(parent: &mut Gd<Node>, path: &str, herbs: i64) -> Option<Gd<Node>> {
    let mut bag = make("ItemBag")?;
    bag.set_name(path);
    parent.add_child(&bag);
    add(&bag, herbs);
    Some(bag)
}

fn add(bag: &Gd<Node>, herbs: i64) {
    call(bag, "add_item", &[name("herb"), herbs.to_variant()]);
}

fn herbs(journal: &Gd<Node>) -> Option<i64> {
    count(&call(journal, "get_level", &[name("herbs")]))
}

fn listeners(bag: &Gd<Node>) -> Option<usize> {
    size(&call(
        bag,
        "get_signal_connection_list",
        &[name("items_changed")],
    ))
}

/// What a frame does to the journal.
fn frame(journal: &Gd<Node>) {
    journal.clone().notify(NodeNotification::PROCESS);
}

pub(super) fn rebag(parent: Gd<Node>) -> Vec<(&'static str, bool)> {
    made(probe(parent), "journal_follows_its_bag")
}

fn probe(mut parent: Gd<Node>) -> Option<Vec<(&'static str, bool)>> {
    // A holds what it held before the journal; B takes its path while the journal is away.
    let first = bag_in(&mut parent, "Pack", 2)?;
    let mut journal = make("QuestJournal")?;
    journal.set("bag", &NodePath::from("../Pack").to_variant());
    parent.add_child(&journal);
    let began = herbs(&journal) == Some(2) && listeners(&first) == Some(1);
    parent.remove_child(&journal);
    parent.remove_child(&first);
    let second = bag_in(&mut parent, "Pack", 3)?;
    for _ in 0..2 {
        parent.add_child(&journal);
        parent.remove_child(&journal);
    }
    parent.add_child(&journal);
    add(&first, 5);
    let ignored = herbs(&journal) == Some(3) && listeners(&first) == Some(0);
    add(&second, 1);
    let reentered = herbs(&journal) == Some(4) && listeners(&second) == Some(1);

    // Another node takes the path while the journal stays: the next frame finds it.
    parent.remove_child(&second);
    let third = bag_in(&mut parent, "Pack", 7)?;
    frame(&journal);
    let replaced =
        herbs(&journal) == Some(7) && listeners(&second) == Some(0) && listeners(&third) == Some(1);
    add(&second, 1);
    add(&third, 1);
    let only_new = herbs(&journal) == Some(8);
    second.free();

    // A frame with nothing new never looks into the bag: held for writing, it would refuse.
    let mut held = third.clone().try_cast::<ItemBag>().ok()?;
    let quiet = {
        let _writing = held.bind_mut();
        frame(&journal);
        true
    };

    // The path moves to a bag that is not there yet, and the bag comes later.
    journal.set("bag", &NodePath::from("../Late").to_variant());
    frame(&journal);
    let left = listeners(&third) == Some(0);
    let late = bag_in(&mut parent, "Late", 6)?;
    frame(&journal);
    let arrived = herbs(&journal) == Some(6) && listeners(&late) == Some(1);
    add(&late, 1);
    let followed = herbs(&journal) == Some(7);

    // A record loaded right after a replacement reads the new bag and listens to it.
    let record = call(&journal, "save_bytes", &[]);
    parent.remove_child(&late);
    let fifth = bag_in(&mut parent, "Late", 9)?;
    let loaded = call(&journal, "load_bytes", &[record]).try_to::<bool>();
    let read = matches!(loaded, Ok(true))
        && herbs(&journal) == Some(9)
        && listeners(&late) == Some(0)
        && listeners(&fifth) == Some(1);

    journal.free();
    let freed = listeners(&fifth) == Some(0);
    for spare in [first, third, late, fifth] {
        spare.free();
    }
    Some(vec![
        (
            "a_journal_back_in_the_tree_hears_only_the_bag_at_its_path",
            began && ignored && reentered,
        ),
        (
            "a_bag_replaced_under_a_journal_is_followed",
            replaced && only_new,
        ),
        ("a_quiet_frame_never_looks_into_the_bag", quiet),
        (
            "a_bag_that_comes_late_is_followed",
            left && arrived && followed,
        ),
        (
            "a_record_loaded_after_a_replacement_reads_the_new_bag",
            read,
        ),
        ("a_freed_journal_leaves_its_living_bag", freed),
    ])
}
