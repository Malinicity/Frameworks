//! The journal through the engine (8.10): one listener, one reaction for each event, and the
//! levels of the owner as it is now.

use super::{count, counter, made, make, name, size, yes};
use gas_godot::with_world;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

const HERO_BAG: &str = "../../Hero/Bag";

fn journal_in(parent: &mut Gd<Node>, bag: &str) -> Option<Gd<Node>> {
    let mut journal = make("QuestJournal")?;
    journal.set("bag", &NodePath::from(bag).to_variant());
    parent.add_child(&journal);
    Some(journal)
}

fn ask(journal: &Gd<Node>, method: &str, args: &[Variant]) -> Variant {
    journal.clone().upcast::<Object>().call(method, args)
}

fn level(journal: &Gd<Node>, level: &str) -> Option<i64> {
    count(&ask(journal, "get_level", &[name(level)]))
}

fn mana(actor: &mut Gd<Object>, value: f64) {
    actor.call("set_base_attribute", &[name("Mana"), value.to_variant()]);
}

fn connections(bag: &mut Gd<Object>) -> Option<usize> {
    size(&bag.call("get_signal_connection_list", &[name("items_changed")]))
}

/// A journal freed and made again several times with its owner alive, and one that leaves the
/// tree and comes back, always follow the owner and the bag as they are now.
pub(super) fn journals(
    hero: Gd<Node>,
    parent: Gd<Node>,
    bag: Gd<Node>,
) -> Vec<(&'static str, bool)> {
    made(
        journals_probe(hero, parent, bag),
        "journal_can_be_made_again",
    )
}

fn journals_probe(
    hero: Gd<Node>,
    mut parent: Gd<Node>,
    bag: Gd<Node>,
) -> Option<Vec<(&'static str, bool)>> {
    let mut hero = hero.upcast::<Object>();
    let mut bag = bag.upcast::<Object>();
    let wired = connections(&mut bag);
    let mut follows = true;
    let mut cycles = 0;
    for held in [20.0, 35.0, 60.0] {
        let journal = journal_in(&mut parent, "../Bag")?;
        mana(&mut hero, held);
        follows &= level(&journal, "mana") == Some(held as i64);
        journal.free();
        cycles += 1;
    }
    let unwired = connections(&mut bag) == wired;

    // Out of the tree and back: one log, one listener, one reaction for each event.
    let again = journal_in(&mut parent, "../Bag")?;
    parent.remove_child(&again);
    parent.add_child(&again);
    mana(&mut hero, 44.0);
    let back = level(&again, "mana");
    let (told, listener) = counter("hear_progress");
    again
        .clone()
        .upcast::<Object>()
        .connect("objective_progressed", &listener);
    ask(&again, "accept_quest", &[name("hunt_wolves")]);
    hero.call(
        "send_gameplay_event",
        &[name("Event.Kill.Wolf"), 1.0.to_variant()],
    );
    let counted = count(&ask(
        &again,
        "quest_progress",
        &[name("hunt_wolves"), 0.to_variant()],
    ));
    // Any operation announces what the event did.
    ask(&again, "set_level", &[name("fame"), 1.to_variant()]);
    let once = told.get() == 1;
    again.free();

    // A listener of the journal asks the journal again while it is being told.
    let asked = journal_in(&mut parent, "../Bag")?;
    let state = Rc::new(Cell::new(None::<i64>));
    let (keep, itself) = (Rc::clone(&state), asked.clone());
    let listener = Callable::from_fn("hear_state", move |_| {
        keep.set(count(&ask(&itself, "quest_state", &[name("gather_herbs")])));
    });
    asked
        .clone()
        .upcast::<Object>()
        .connect("quest_state_changed", &listener);
    let accepted = ask(&asked, "accept_quest", &[name("gather_herbs")]);
    asked.free();
    // Freed while the owner lives on, and the owner still answers.
    let alive = hero.call("set_base_attribute", &[name("Mana"), 10.0.to_variant()]);

    let held = |bag: &mut Gd<Object>| count(&bag.call("count_of", &[name("herb")]));
    // What the bag already holds counts in a journal made now, and a change counts at once.
    bag.call("add_item", &[name("herb"), 2.to_variant()]);
    let late = journal_in(&mut parent, "../Bag")?;
    let carried = level(&late, "herbs") == held(&mut bag) && held(&mut bag) >= Some(2);
    bag.call("add_item", &[name("herb"), 1.to_variant()]);
    let at_once = level(&late, "herbs") == held(&mut bag);

    // A record with older levels is read again from the owner and the bag as they are.
    let record = ask(&late, "save_bytes", &[]);
    mana(&mut hero, 31.0);
    bag.call("add_item", &[name("herb"), 1.to_variant()]);
    hero.call("apply_effect", &[name("Blessing"), 1.0.to_variant()]);
    let loaded = yes(&ask(&late, "load_bytes", std::slice::from_ref(&record)));
    let now = hero
        .call("get_attribute", &[name("Mana")])
        .try_to::<f64>()
        .ok()
        .map(|value| value as i64);
    let current = now.is_some()
        && level(&late, "mana") == now
        && level(&late, "herbs") == held(&mut bag)
        && level(&late, "blessed") == Some(1);
    hero.call("remove_effect", &[name("Blessing")]);

    // What a payment took is read before any listener is told of the payment.
    ask(&late, "accept_quest", &[name("gather_herbs")]);
    let seen = Rc::new(Cell::new(None::<i64>));
    let (keep, itself) = (Rc::clone(&seen), late.clone());
    let listener = Callable::from_fn("hear_paid", move |args: &[&Variant]| {
        if args
            .first()
            .is_some_and(|quest| quest.to_string() == "gather_herbs")
        {
            keep.set(level(&itself, "herbs"));
        }
    });
    late.clone()
        .upcast::<Object>()
        .connect("quest_state_changed", &listener);
    let paid = yes(&ask(&late, "turn_in_quest", &[name("gather_herbs")]));
    let fresh = seen.get() == held(&mut bag);
    late.free();
    Some(vec![
        (
            "a_journal_made_again_follows_the_owner_as_it_is",
            cycles == 3 && follows,
        ),
        ("a_freed_journal_leaves_no_listener_on_the_bag", unwired),
        (
            "a_journal_that_left_the_tree_comes_back_listening",
            back == Some(44),
        ),
        ("one_event_counts_once", counted == Some(1) && once),
        ("a_freed_journal_leaves_the_owner_working", yes(&alive)),
        (
            "a_journal_can_be_asked_while_it_announces",
            yes(&accepted) && state.get() == Some(2),
        ),
        ("a_new_journal_reads_what_the_bag_holds", carried),
        ("a_change_of_the_bag_counts_at_once", at_once),
        (
            "an_older_record_reflects_the_owner_as_it_is",
            loaded && current,
        ),
        ("a_payment_is_read_before_it_is_announced", paid && fresh),
    ])
}

/// A journal moved to another actor, one that left and returned while the world was at work, one
/// whose actor is gone and one that a listener takes away while it is told.
pub(super) fn lifecycle(
    hero: Gd<Node>,
    foe: Gd<Node>,
    parent: Gd<Node>,
) -> Vec<(&'static str, bool)> {
    made(lifecycle_probe(hero, foe, parent), "journal_can_be_moved")
}

fn lifecycle_probe(
    hero: Gd<Node>,
    foe: Gd<Node>,
    mut parent: Gd<Node>,
) -> Option<Vec<(&'static str, bool)>> {
    let mut other = foe.get_parent()?;
    let mut root = parent.get_parent()?;
    let mut hero = hero.upcast::<Object>();
    let mut foe = foe.upcast::<Object>();
    let moved = journal_in(&mut parent, HERO_BAG)?;
    parent.remove_child(&moved);
    other.add_child(&moved);
    mana(&mut foe, 12.0);
    mana(&mut hero, 77.0);
    let follows_new = level(&moved, "mana") == Some(12);
    moved.free();

    let busy = journal_in(&mut parent, HERO_BAG)?;
    let cycled = with_world(|_| {
        parent.remove_child(&busy);
        parent.add_child(&busy);
    })
    .is_ok();
    mana(&mut hero, 23.0);
    let heard = level(&busy, "mana") == Some(23);
    busy.free();

    let mut ghost = Node::new_alloc();
    root.add_child(&ghost);
    let mut body = make("AbilitySystemComponent")?;
    let sets: Array<GString> = [GString::from("combatant")].into_iter().collect();
    body.set("attribute_sets", &sets.to_variant());
    ghost.add_child(&body);
    let orphan = journal_in(&mut ghost, "../../Hero/Bag")?;
    let record = ask(&orphan, "save_bytes", &[]);
    body.free();
    let refused = !yes(&ask(&orphan, "load_bytes", std::slice::from_ref(&record)));
    ghost.free();

    let mut bag = parent.get_node_or_null("Bag")?.upcast::<Object>();
    let wired = connections(&mut bag);
    let taken = journal_in(&mut parent, "../Bag")?;
    let (mut owner, mut leaving) = (parent.clone(), taken.clone());
    let listener = Callable::from_fn("take_journal", move |_| {
        if leaving.is_inside_tree() {
            owner.remove_child(&leaving);
            leaving.queue_free();
        }
    });
    taken
        .clone()
        .upcast::<Object>()
        .connect("quest_state_changed", &listener);
    let accepted = yes(&ask(&taken, "accept_quest", &[name("hunt_wolves")]));
    let gone = !taken.is_inside_tree() && connections(&mut bag) == wired;
    let works = yes(&hero.call("set_base_attribute", &[name("Mana"), 10.0.to_variant()]));
    Some(vec![
        ("a_journal_moved_to_another_actor_follows_it", follows_new),
        (
            "a_journal_that_returned_while_the_world_worked_hears_again",
            cycled && heard,
        ),
        ("a_record_is_refused_when_its_actor_is_gone", refused),
        (
            "a_listener_may_take_the_journal_away_while_told",
            accepted && gone && works,
        ),
    ])
}
