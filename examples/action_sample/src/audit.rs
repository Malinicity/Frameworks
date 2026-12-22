//! What the closed audit findings promise, asked through the engine by name: two grants of one
//! ability told apart, a bag that is handed to itself, and a journal that is freed and made again
//! while its owner lives on.

use godot::classes::ClassDb;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

fn yes(answer: &Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

fn count(answer: &Variant) -> Option<i64> {
    answer.try_to::<i64>().ok()
}

fn name(text: &str) -> Variant {
    StringName::from(text).to_variant()
}

fn size(answer: &Variant) -> Option<usize> {
    answer
        .try_to::<VarArray>()
        .ok()
        .map(|list| list.len())
        .or_else(|| count(&answer.call("size", &[])).and_then(|held| usize::try_from(held).ok()))
}

/// Grants of one ability that an actor holds twice (8.12): the call by name takes the first, the
/// handle takes the one that was meant, and a handle of another actor takes nothing.
pub fn grants(owner: Gd<Node>, other: Gd<Node>) -> Vec<(&'static str, bool)> {
    let other_node = other.clone();
    let (mut hero, mut foe) = (owner.upcast::<Object>(), other.upcast::<Object>());
    let before = size(&hero.call("ability_grants", &[name("Mend")]));
    let a = hero.call("grant_ability_ref", &[name("Mend")]);
    let b = hero.call("grant_ability_ref", &[name("Mend")]);
    let both = size(&hero.call("ability_grants", &[name("Mend")]));
    let bound = hero.call(
        "bind_grant_input",
        &[b.clone(), 1.to_variant(), true.to_variant()],
    );
    hero.call("set_base_attribute", &[name("Mana"), 50.0.to_variant()]);
    let activated = hero.call("try_activate_grant", std::slice::from_ref(&b));
    let stolen = foe.call("remove_grant", std::slice::from_ref(&b));
    let foreign = foe.call(
        "bind_grant_input",
        &[b.clone(), 2.to_variant(), true.to_variant()],
    );
    let removed = hero.call("remove_grant", std::slice::from_ref(&b));
    let stale = hero.call("remove_grant", std::slice::from_ref(&b));
    let left = size(&hero.call("ability_grants", &[name("Mend")]));
    let kept = hero.call("try_activate_grant", std::slice::from_ref(&a));
    let to = other_node.to_variant();
    let on = hero.call("activate_grant_on", &[a.clone(), name("Event.Strike"), to]);
    let confirmed = hero.call("confirm_input", &[]);
    let cancelled = hero.call("cancel_input", &[]);
    hero.call("remove_grant", &[a]);
    let after = before.map(|held| held + 2);
    vec![
        (
            "two_grants_of_one_ability_are_told_apart",
            both == after && both != before,
        ),
        (
            "a_grant_is_bound_and_activated_by_its_handle",
            yes(&bound) && yes(&activated),
        ),
        (
            "another_actor_cannot_remove_or_bind_a_grant",
            !yes(&stolen) && !yes(&foreign),
        ),
        (
            "the_owner_removes_only_that_grant",
            yes(&removed) && !yes(&stale) && left == before.map(|held| held + 1) && yes(&kept),
        ),
        ("a_grant_is_activated_on_a_target_by_an_event", yes(&on)),
        (
            "input_is_confirmed_and_cancelled_by_the_component",
            yes(&confirmed) && yes(&cancelled),
        ),
    ]
}

/// A bag handed to itself, and one handed to another while a listener reads the source (8.11).
pub fn transfers(bag: Gd<Node>, chest: Gd<Node>) -> Vec<(&'static str, bool)> {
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

/// A journal freed and made again several times with its owner alive, and one that leaves the
/// tree and comes back, always follow the owner as it is now (8.10).
pub fn journals(hero: Gd<Node>, parent: Gd<Node>) -> Vec<(&'static str, bool)> {
    let mut hero = hero.upcast::<Object>();
    let mut parent = parent;
    let mut follows = true;
    let mut cycles = 0;
    for mana in [20.0, 35.0, 60.0] {
        let Some(made) = ClassDb::singleton()
            .instantiate("QuestJournal")
            .try_to::<Gd<Node>>()
            .ok()
        else {
            return vec![("journal_can_be_made_again", false)];
        };
        let mut journal = made;
        journal.set("bag", &NodePath::from("../Bag").to_variant());
        parent.add_child(&journal);
        hero.call("set_base_attribute", &[name("Mana"), mana.to_variant()]);
        let level = journal
            .clone()
            .upcast::<Object>()
            .call("get_level", &[name("mana")]);
        follows &= count(&level) == Some(mana as i64);
        journal.free();
        cycles += 1;
    }
    // Out of the tree and back: one log, one listener, the owner as it is.
    let Some(mut again) = ClassDb::singleton()
        .instantiate("QuestJournal")
        .try_to::<Gd<Node>>()
        .ok()
    else {
        return vec![("journal_can_be_made_again", false)];
    };
    again.set("bag", &NodePath::from("../Bag").to_variant());
    parent.add_child(&again);
    parent.remove_child(&again);
    parent.add_child(&again);
    hero.call("set_base_attribute", &[name("Mana"), 44.0.to_variant()]);
    let back = again
        .clone()
        .upcast::<Object>()
        .call("get_level", &[name("mana")]);
    again.free();
    // A listener of the journal asks the journal again while it is being told.
    let Some(mut asked) = ClassDb::singleton()
        .instantiate("QuestJournal")
        .try_to::<Gd<Node>>()
        .ok()
    else {
        return vec![("journal_can_be_made_again", false)];
    };
    asked.set("bag", &NodePath::from("../Bag").to_variant());
    parent.add_child(&asked);
    let state = Rc::new(Cell::new(None::<i64>));
    let (keep, mut itself) = (Rc::clone(&state), asked.clone().upcast::<Object>());
    let listener = Callable::from_fn("hear_state", move |_| {
        keep.set(count(&itself.call("quest_state", &[name("gather_herbs")])));
    });
    asked
        .clone()
        .upcast::<Object>()
        .connect("quest_state_changed", &listener);
    let accepted = asked
        .clone()
        .upcast::<Object>()
        .call("accept_quest", &[name("gather_herbs")]);
    asked.free();
    // Freed while the owner lives on, and the owner still answers.
    let alive = hero.call("set_base_attribute", &[name("Mana"), 10.0.to_variant()]);
    vec![
        (
            "a_journal_made_again_follows_the_owner_as_it_is",
            cycles == 3 && follows,
        ),
        (
            "a_journal_that_left_the_tree_comes_back_listening",
            count(&back) == Some(44),
        ),
        ("a_freed_journal_leaves_the_owner_working", yes(&alive)),
        (
            "a_journal_can_be_asked_while_it_announces",
            yes(&accepted) && state.get() == Some(2),
        ),
    ]
}

/// A listener that asks the bag what it wears, while the bag tells that it changed because
/// something was worn or taken off (8.11).
pub fn wearing(bag: Gd<Node>) -> Vec<(&'static str, bool)> {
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

/// What a notice answers when it is read inside its own signal (8.12): the kind, the grant it
/// speaks of with its number, the run, and the commit, the end and the application it tells.
pub fn notices(owner: Gd<Node>) -> Vec<(&'static str, bool)> {
    use std::cell::RefCell;
    type Read = (
        String,
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Option<i64>,
    );
    let mut owner = owner.upcast::<Object>();
    let heard: Rc<RefCell<Vec<Read>>> = Rc::new(RefCell::new(Vec::new()));
    let signals = [
        "ability_granted",
        "ability_activated",
        "ability_committed",
        "ability_runtime_ended",
        "gameplay_effect_application_finished",
    ];
    let mut kept = Vec::new();
    for signal in signals {
        let heard = Rc::clone(&heard);
        let listener = Callable::from_fn("read_notice", move |args: &[&Variant]| {
            let Some(notice) = args.first() else { return };
            let ask = |method: &str| notice.call(method, &[]);
            let kind = ask("notice_kind").stringify().to_string();
            let grant = ask("grant_ref");
            let number = grant
                .try_to::<Gd<Object>>()
                .ok()
                .and_then(|mut held| count(&held.call("number", &[])));
            let number_of = |method: &str| count(&ask(method));
            let read = (
                kind,
                number,
                number_of("activation_number"),
                number_of("commit_succeeded"),
                number_of("was_cancelled"),
                number_of("application_succeeded"),
            );
            heard.borrow_mut().push(read);
        });
        owner.connect(signal, &listener);
        kept.push((signal, listener));
    }
    let grant = owner.call("grant_ability_ref", &[name("Mend")]);
    owner.call("set_base_attribute", &[name("Mana"), 50.0.to_variant()]);
    let activated = owner.call("try_activate_grant", std::slice::from_ref(&grant));
    for (signal, listener) in &kept {
        owner.disconnect(*signal, listener);
    }
    owner.call("remove_grant", &[grant]);
    let heard = heard.borrow();
    let kind = |wanted: &'static str| heard.iter().filter(move |read| read.0 == wanted);
    let numbered = heard
        .iter()
        .any(|read| read.1.is_some_and(|number| number > 0));
    vec![
        (
            "a_notice_tells_its_kind_and_the_grant_it_speaks_of",
            yes(&activated)
                && kind("ability_granted").count() == 1
                && kind("ability_activated").count() == 1
                && numbered,
        ),
        (
            "a_notice_tells_the_run_the_commit_and_the_end",
            kind("ability_activated").all(|read| read.2.is_some_and(|run| run > 0))
                && kind("ability_committed").any(|read| read.3 == Some(1))
                && heard
                    .iter()
                    .any(|read| read.4.is_some_and(|ended| ended == 0 || ended == 1)),
        ),
        (
            "a_question_that_does_not_apply_is_answered_with_minus_one",
            kind("ability_granted")
                .all(|read| read.2 == Some(-1) && read.3 == Some(-1) && read.4 == Some(-1)),
        ),
    ]
}
