//! What the closed audit findings promise, asked through the engine by name: two grants of one
//! ability told apart, the bags, the journal and the trade of the smith.

mod bags;
mod bundles;
mod journals;
pub mod lost;
mod rebag;
mod saves;
mod sessions;
mod trade;

use godot::classes::ClassDb;
use godot::prelude::*;
use std::cell::{Cell, RefCell};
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

fn make(class: &str) -> Option<Gd<Node>> {
    ClassDb::singleton()
        .instantiate(class)
        .try_to::<Gd<Node>>()
        .ok()
}

/// Every probe of this module, in the order that leaves the next one what it expects.
pub fn all(
    bag: Gd<Node>,
    chest: Gd<Node>,
    foe: Gd<Node>,
    hero: Gd<Node>,
    owner: Gd<Node>,
) -> Vec<(&'static str, bool)> {
    let mut receipts = bags::wearing(bag.clone());
    receipts.extend(bags::transfers(bag.clone(), chest));
    receipts.extend(bags::positions(foe.clone()));
    receipts.extend(bags::leaving(foe.clone()));
    receipts.extend(saves::worn(foe.clone()));
    receipts.extend(notices(foe.clone()));
    receipts.extend(grants(foe.clone(), hero.clone()));
    receipts.extend(journals::journals(hero.clone(), owner.clone(), bag.clone()));
    receipts.extend(journals::lifecycle(hero.clone(), foe, owner.clone()));
    receipts.extend(rebag::rebag(owner.clone()));
    receipts.extend(sessions::sessions(owner.clone()));
    receipts.extend(bundles::bundles(owner.clone()));
    receipts.extend(trade::trade(owner));
    receipts
}

/// Grants of one ability that an actor holds twice (8.12): the call by name takes the first, the
/// handle takes the one that was meant, and a handle of another actor takes nothing.
fn grants(owner: Gd<Node>, other: Gd<Node>) -> Vec<(&'static str, bool)> {
    let other_node = other.clone();
    let (mut hero, mut foe) = (owner.upcast::<Object>(), other.upcast::<Object>());
    let others = size(&foe.call("ability_grants", &[name("Mend")]));
    let before = size(&hero.call("ability_grants", &[name("Mend")]));
    let a = hero.call("grant_ability_ref", &[name("Mend")]);
    let b = hero.call("grant_ability_ref", &[name("Mend")]);
    let both = size(&hero.call("ability_grants", &[name("Mend")]));
    let bound = hero.call(
        "bind_grant_input",
        &[b.clone(), 1.to_variant(), true.to_variant()],
    );
    // What cannot be paid is refused with the reason the component tells.
    let reason = Rc::new(RefCell::new(String::new()));
    let heard = Rc::clone(&reason);
    let listener = Callable::from_fn("hear_failure", move |args: &[&Variant]| {
        if let Some(tag) = args.get(1) {
            *heard.borrow_mut() = tag.to_string();
        }
    });
    hero.connect("ability_activation_failed_with_tag", &listener);
    hero.call("set_base_attribute", &[name("Mana"), 0.0.to_variant()]);
    let unpaid = hero.call("try_activate_grant", std::slice::from_ref(&b));
    hero.disconnect("ability_activation_failed_with_tag", &listener);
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
    let end = size(&hero.call("ability_grants", &[name("Mend")]));
    let others_end = size(&foe.call("ability_grants", &[name("Mend")]));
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
            "a_refused_activation_tells_its_reason",
            !yes(&unpaid) && reason.borrow().as_str() == "Ability.Failed.Cost",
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
        (
            "both_actors_are_left_with_the_grants_they_had",
            end == before && others_end == others,
        ),
    ]
}

/// What a notice answers when it is read inside its own signal (8.12): the kind, the grant it
/// speaks of with its number, the run, and the commit, the end and the application it tells.
fn notices(owner: Gd<Node>) -> Vec<(&'static str, bool)> {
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

/// The receipts of a probe, or one that fails when its nodes could not be made.
fn made(probe: Option<Vec<(&'static str, bool)>>, what: &'static str) -> Vec<(&'static str, bool)> {
    let Some(receipts) = probe else {
        return vec![(what, false)];
    };
    receipts
}

/// A count kept by a listener that takes no argument it reads.
fn counter(label: &'static str) -> (Rc<Cell<u32>>, Callable) {
    let told = Rc::new(Cell::new(0_u32));
    let hear = Rc::clone(&told);
    let listener = Callable::from_fn(label, move |_| hear.set(hear.get() + 1));
    (told, listener)
}
