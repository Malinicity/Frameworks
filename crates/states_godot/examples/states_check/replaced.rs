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
    let mut held = true;
    for (name, signal, told) in [
        ("a_run_gone_at_an_event_says_no_end", "event_unhandled", 0),
        ("a_run_gone_at_its_failure_does_not_finish", "failed", 1),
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
        doomed.connect(signal, &again);
        tick(&mut doomed, 1).await;
        doomed.disconnect(signal, &again);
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
