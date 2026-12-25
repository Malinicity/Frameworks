//! What a listener leaves behind: what was given to a run a restore replaces,
//! what is said of a run that is gone, and why a query could not look.

use crate::drive::{listen, tick};
use crate::reports::runner;
use crate::{active, check};
use gas_godot::AbilitySystemComponent;
use godot::classes::Node;
use godot::prelude::*;
use states_godot::StateTreeRunner;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What was given while the tree was lent belongs to the run that was live: a
/// restore that lands drops it, one that is refused leaves it.
pub(crate) async fn given_before_a_restore(root: &Gd<Node>) -> bool {
    let mut timer = runner(root, "Timer");
    timer.bind_mut().start();
    let other = timer.bind().save_state();
    timer.bind_mut().stop();
    let mut watch = runner(root, "Watch");
    let cancelled = listen(&mut watch, "event_cancelled");
    let armed: Rc<Cell<bool>> = Rc::default();
    let (give, mut inside) = (Rc::clone(&armed), watch.clone());
    let hero = root.get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent");
    hero.signals().tag_added().connect(move |tag| {
        if tag.to_string().as_str() == "State.Combat" && give.replace(false) {
            inside.bind_mut().post_event("Die".into());
            inside.bind_mut().complete_task("Swing".into(), true);
        }
    });
    // The record a listener restores as the tree enters the attack.
    let next: Rc<RefCell<Option<PackedByteArray>>> = Rc::default();
    let (record, mut inside) = (Rc::clone(&next), watch.clone());
    watch.signals().state_changed().connect(move |name| {
        if name == "Attack" {
            let held = record.borrow_mut().take();
            if let Some(held) = held {
                inside.bind_mut().restore_state(held);
            }
        }
    });
    let swinging = |watch: &Gd<StateTreeRunner>| watch.bind().pending_tasks().contains("Swing");
    watch.bind_mut().start();
    watch.bind_mut().post_event("Engage".into());
    tick(&mut watch, 1).await;
    let saved = watch.bind().save_state();
    let mut held = check("an_attack_is_saved", !saved.is_empty() && swinging(&watch));
    // A record of this tree lands; one of another tree is refused.
    for (name, record, lands) in [
        (
            "a_restore_drops_what_the_replaced_run_was_given",
            saved,
            true,
        ),
        ("a_refused_restore_leaves_what_was_given", other, false),
    ] {
        watch.bind_mut().stop();
        cancelled.borrow_mut().clear();
        watch.bind_mut().start();
        watch.bind_mut().post_event("Engage".into());
        armed.set(true);
        *next.borrow_mut() = Some(record);
        tick(&mut watch, 1).await;
        let as_given = if lands {
            *cancelled.borrow() == ["Die"] && swinging(&watch)
        } else {
            cancelled.borrow().is_empty() && !swinging(&watch)
        };
        tick(&mut watch, 1).await;
        let end = if lands { "Attack" } else { "Dead" };
        held &= check(name, as_given && active(&watch) == end);
    }
    watch.bind_mut().stop();
    held
}

/// A listener that ends or replaces the run as it fails leaves it nothing more
/// to say but the events it never examined.
pub(crate) async fn gone_run(root: &Gd<Node>) -> bool {
    let mut doomed = runner(root, "Doomed");
    let cancelled = listen(&mut doomed, "event_cancelled");
    let failed = listen(&mut doomed, "failed");
    let finished = listen(&mut doomed, "finished");
    let mut inside = doomed.clone();
    let again = Callable::from_fn("again", move |_| {
        inside.bind_mut().stop();
        inside.bind_mut().start();
    });
    // The run has ended by the time it is told, so a start alone replaces it.
    let mut inside = doomed.clone();
    let start = Callable::from_fn("start", move |_| {
        inside.bind_mut().start();
    });
    let mut held = true;
    for (name, signal, act, told) in [
        (
            "a_run_gone_at_an_event_says_no_end",
            "event_unhandled",
            &again,
            0,
        ),
        (
            "a_run_gone_at_its_failure_does_not_finish",
            "failed",
            &again,
            1,
        ),
        ("a_start_alone_replaces_an_ended_run", "failed", &start, 1),
    ] {
        doomed.bind_mut().stop();
        doomed.bind_mut().start();
        doomed.bind_mut().complete_task("Try".into(), false);
        tick(&mut doomed, 1).await;
        doomed.bind_mut().post_event("Nobody".into());
        doomed.bind_mut().post_event("Nobody".into());
        cancelled.borrow_mut().clear();
        failed.borrow_mut().clear();
        finished.borrow_mut().clear();
        doomed.connect(signal, act);
        tick(&mut doomed, 1).await;
        doomed.disconnect(signal, act);
        let silent = failed.borrow().len() == told && finished.borrow().is_empty();
        held &= check(name, silent && *cancelled.borrow() == ["Nobody"]);
    }
    doomed.bind_mut().stop();
    held
}

/// A query that is refused is named, and so is why.
pub(crate) fn refused_queries(root: &Gd<Node>) -> bool {
    let mut watch = runner(root, "Watch");
    let began = watch.bind_mut().start();
    let refused = ["Nowhere", "Flank", "Surround"]
        .iter()
        .all(|name| !watch.bind_mut().request_query((*name).into()));
    watch.bind_mut().stop();
    check(
        "a_query_with_nothing_to_look_with_is_refused",
        began && refused,
    )
}

/// The requests the query service holds at once: the slots of its work profile.
const SLOTS: usize = 32;

/// A request beyond the slots of the service is refused until one is given up.
/// Asked of a 3D world, with no physics frame between the requests.
pub(crate) fn full_service(root: &Gd<Node>) -> bool {
    let mut hero = root.get_node_as::<Node>("Hero");
    let mut askers = Vec::new();
    let mut started = true;
    for _ in 0..=SLOTS {
        let mut asker = StateTreeRunner::new_alloc();
        asker.set("tree_name", &"Guard".to_variant());
        asker.set("auto_start", &false.to_variant());
        asker.set("auto_tick", &false.to_variant());
        hero.add_child(&asker);
        started &= asker.bind_mut().start();
        askers.push(asker);
    }
    let ask = |asker: &mut Gd<StateTreeRunner>| asker.bind_mut().request_query("Flank".into());
    let (mut refused, mut again) = (false, false);
    if let Some((last, others)) = askers.split_last_mut() {
        let filled = others.iter_mut().map(ask).filter(|asked| *asked).count();
        refused = started && filled == SLOTS && !ask(last);
        let given_up = others.first_mut();
        let dropped = given_up.is_some_and(|first| first.bind_mut().cancel_query("Flank".into()));
        again = dropped && ask(last);
    }
    for asker in askers {
        asker.free();
    }
    let held = check("a_request_beyond_the_services_slots_is_refused", refused);
    check("a_slot_given_up_is_asked_for_again", again) && held
}
