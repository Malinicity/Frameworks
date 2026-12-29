//! Signals of other objects: waiting for one with what it carries, a limit of time and an object
//! that may go, and joining one to a function.

use crate::ops::{ask, emit, hear, int, listen, new_node, text};
use crate::plan::Plan;
use crate::{Done, Scenario, say};
use godot::classes::{Node, Resource, Timer};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Heard = Rc<RefCell<Vec<i64>>>;

fn list(heard: &Heard) -> Variant {
    let held: Array<i64> = heard.borrow().iter().copied().collect();
    held.to_variant()
}

fn joined(bell: &Gd<Node>) -> Variant {
    ask(bell, "get_signal_connection_list", &[text("rang")]).call("size", &[])
}

fn ring(bell: &Gd<Node>, amount: i64, carried: &[i64]) {
    let typed: Array<i64> = carried.iter().copied().collect();
    emit(
        bell,
        "rang",
        &[
            int(amount),
            Resource::new_gd().to_variant(),
            typed.to_variant(),
        ],
    );
}

pub(super) fn listeners(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(ear), Some(bell), Some(other)) =
        (new_node("Ear"), new_node("Bell"), new_node("Bell"))
    else {
        say(&[text("MISSING Ear or Bell")]);
        return Box::new(Done);
    };
    for held in [&ear, &bell, &other] {
        host.add_child(held);
    }
    let heard: Heard = Rc::new(RefCell::new(Vec::new()));
    let into = Rc::clone(&heard);
    listen(
        &ear,
        "said",
        &hear("said", move |arguments| {
            if let Some(Ok(n)) = arguments.first().map(|held| held.try_to::<i64>()) {
                into.borrow_mut().push(n);
            }
        }),
    );
    let (e, b, o, h) = (ear.clone(), bell.clone(), other, Rc::clone(&heard));
    let begin = |ear: &Gd<Node>, at: &Gd<Node>| emit(ear, "begin", &[at.to_variant()]);
    let mut plan = Plan::new().frames(1);
    // What arrives after the wait is armed, once, and from that object only.
    plan = plan
        .run({
            let (e, b, o) = (e.clone(), b.clone(), o.clone());
            move |_| {
                begin(&e, &b);
                ring(&o, 9, &[1]);
                ring(&b, 5, &[10, 20]);
                ring(&b, 6, &[]);
            }
        })
        .wait_for(0.1)
        .run({
            let (b, h) = (b.clone(), Rc::clone(&h));
            move |_| say(&[text("CARRIED "), list(&h), text(" "), joined(&b)])
        });
    // Nobody rings: the time runs out, and what rings later finds nobody.
    plan = plan
        .run({
            let (e, b, h) = (e.clone(), b.clone(), Rc::clone(&h));
            move |_| {
                h.borrow_mut().clear();
                begin(&e, &b);
            }
        })
        .wait_for(0.5)
        .run({
            let b = b.clone();
            move |_| ring(&b, 7, &[])
        })
        .wait_for(0.1)
        .run({
            let (b, h) = (b.clone(), Rc::clone(&h));
            move |_| say(&[text("LATE "), list(&h), text(" "), joined(&b)])
        });
    // The object goes before it rings. Two waits of one node, each its own.
    plan = plan
        .run({
            let (e, b, h) = (e.clone(), b.clone(), Rc::clone(&h));
            move |host| {
                h.borrow_mut().clear();
                if let Some(brief) = new_node("Bell") {
                    host.add_child(&brief);
                    begin(&e, &brief);
                    begin(&e, &b);
                    brief.free();
                }
                ring(&b, 1, &[]);
            }
        })
        .wait_for(0.1)
        .run({
            let h = Rc::clone(&h);
            move |_| {
                h.borrow_mut().sort_unstable();
                say(&[text("LOST "), list(&h)]);
            }
        });
    // The one who waits is paused, leaves the tree and comes back.
    plan = plan
        .run({
            let (e, b, h) = (e.clone(), b.clone(), Rc::clone(&h));
            move |host| {
                h.borrow_mut().clear();
                begin(&e, &b);
                host.remove_child(&e);
                ring(&b, 2, &[]);
                host.add_child(&e);
            }
        })
        .wait_for(0.1)
        .run({
            let h = Rc::clone(&h);
            move |_| say(&[text("AWAY "), list(&h)])
        });
    // The one who waits goes: nothing is left joined.
    let gone = Rc::new(RefCell::new(None::<Gd<Node>>));
    plan = plan
        .run({
            let (h, gone) = (Rc::clone(&h), Rc::clone(&gone));
            move |host| {
                h.borrow_mut().clear();
                if let Some(fresh) = new_node("Ear") {
                    host.add_child(&fresh);
                    *gone.borrow_mut() = Some(fresh);
                }
            }
        })
        .frames(1)
        .run({
            let (e, b, gone) = (e.clone(), b.clone(), Rc::clone(&gone));
            move |_| {
                let Some(fresh) = gone.borrow_mut().take() else {
                    return;
                };
                begin(&fresh, &b);
                say(&[text("JOINED "), joined(&b)]);
                fresh.free();
                say(&[text("FREED "), joined(&b)]);
                begin(&e, &b);
                emit(&e, "forget", &[]);
                say(&[text("CANCELLED "), joined(&b)]);
                // Seventeen at once: the last is refused and the others are heard.
                for _ in 0..17 {
                    begin(&e, &b);
                }
                say(&[text("FULL "), joined(&b)]);
                ring(&b, 3, &[]);
            }
        })
        .wait_for(0.1)
        .run({
            let h = Rc::clone(&h);
            move |_| {
                let threes = h.borrow().iter().filter(|held| **held == 3).count();
                let all = h.borrow().len();
                let count = |held: usize| int(i64::try_from(held).map_or(-1, |value| value));
                say(&[text("ALL "), count(all), text(" "), count(threes)]);
            }
        });
    // Functions joined to the signal of another object.
    plan = plan
        .run({
            let (e, b, h) = (e.clone(), b.clone(), Rc::clone(&h));
            move |_| {
                h.borrow_mut().clear();
                let target = b.to_variant();
                say(&[
                    text("ASKS "),
                    ask(&e, "is_on", std::slice::from_ref(&target)),
                ]);
                ask(&e, "turn_on", std::slice::from_ref(&target));
                ask(&e, "turn_on", std::slice::from_ref(&target));
                say(&[
                    text("ASKS "),
                    ask(&e, "is_on", std::slice::from_ref(&target)),
                ]);
                ring(&b, 4, &[]);
                ask(&e, "turn_off", std::slice::from_ref(&target));
                ask(&e, "turn_off", &[target]);
                ring(&b, 5, &[]);
                say(&[text("ON "), list(&h)]);
                // Every function at once, and not the wait armed on the same signal.
                h.borrow_mut().clear();
                ask(&e, "turn_on", &[b.to_variant()]);
                begin(&e, &b);
                say(&[text("HELD "), joined(&b)]);
                ask(&e, "turn_all_off", &[b.to_variant()]);
                ask(&e, "turn_all_off", &[b.to_variant()]);
                say(&[text("CLEARED "), joined(&b)]);
                ring(&b, 8, &[]);
            }
        })
        .wait_for(0.1)
        .run({
            let (e, b, h) = (e.clone(), b.clone(), Rc::clone(&h));
            move |_| {
                say(&[text("WAITED "), list(&h)]);
                h.borrow_mut().clear();
                ask(&e, "later", &[b.to_variant()]);
                ring(&b, 6, &[]);
                ring(&b, 7, &[]);
                say(&[text("SOON "), list(&h)]);
            }
        })
        .frames(1)
        .run({
            let h = Rc::clone(&h);
            move |_| say(&[text("LATER "), list(&h)])
        });
    // A signal of the engine.
    plan = plan
        .run({
            let (e, h) = (e.clone(), Rc::clone(&h));
            move |host| {
                h.borrow_mut().clear();
                let mut timer = Timer::new_alloc();
                host.add_child(&timer);
                ask(&e, "clock", &[timer.to_variant()]);
                emit(&e, "tick", &[timer.to_variant()]);
                timer.start_ex().time_sec(0.05).done();
            }
        })
        .wait_for(0.2)
        .run({
            let (e, h) = (e, h);
            move |_| {
                say(&[text("TIMER "), list(&h)]);
                ask(&e, "turn_on", &[Variant::nil()]);
            }
        })
        .over();
    plan.begin(host)
}

pub(super) fn interfaces(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(arena), Some(knight), Some(chest)) =
        (new_node("Arena"), new_node("Knight"), new_node("Crate"))
    else {
        say(&[text("MISSING Arena, Knight or Crate")]);
        return Box::new(Done);
    };
    for held in [&arena, &knight, &chest] {
        host.add_child(held);
    }
    let strike = |who: Variant| ask(&arena, "strike", &[who, int(3)]);
    say(&[
        text("STATED "),
        godot::classes::ClassDb::singleton()
            .class_exists("Hurtable")
            .to_variant(),
    ]);
    let first = strike(knight.to_variant());
    let second = strike(knight.to_variant());
    say(&[
        text("KNIGHT "),
        first,
        text(" "),
        second,
        text(" "),
        crate::ops::get(&knight, "health"),
    ]);
    let hit = strike(chest.to_variant());
    say(&[
        text("CRATE "),
        hit,
        text(" "),
        ask(&arena, "can", &[chest.to_variant()]),
        text(" "),
        ask(&arena, "can", &[arena.to_variant()]),
    ]);
    say(&[text("OTHER "), strike(arena.to_variant())]);
    let placed = godot::classes::Node2D::new_alloc();
    host.add_child(&placed);
    say(&[
        text("TURNED "),
        ask(&arena, "turned", &[placed.to_variant()]),
    ]);
    let other = godot::classes::Node2D::new_alloc();
    host.add_child(&other);
    say(&[
        text("TWINS "),
        ask(&arena, "twins", &[placed.to_variant(), placed.to_variant()]),
        text(" "),
        ask(&arena, "twins", &[placed.to_variant(), other.to_variant()]),
    ]);
    say(&[text("NULL "), strike(Variant::nil())]);
    say(&[
        text("STATIC "),
        crate::call("Knight", "tariff", &[int(5)]),
        text(" "),
        ask(&arena, "price", &[]),
    ]);
    let watched = knight.clone();
    Plan::new()
        .frames(1)
        .run({
            let knight = knight.clone();
            move |_| emit(&knight, "rest", &[])
        })
        .until({
            let started = std::cell::Cell::new(None::<u64>);
            move |_| {
                let now = godot::classes::Time::singleton().get_ticks_msec();
                let from = started.get().map_or(now, |held| held);
                started.set(Some(from));
                crate::ops::get(&watched, "rested").to::<i64>() != 0 || now - from >= 3000
            }
        })
        .run(move |_| {
            say(&[
                text("STEP "),
                (crate::ops::get(&knight, "steps").to::<i64>() > 0).to_variant(),
                text(" "),
                crate::ops::get(&knight, "rested"),
            ]);
        })
        .over()
        .begin(host)
}
