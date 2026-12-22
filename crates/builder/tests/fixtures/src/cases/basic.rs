//! The first cases of the native tests: calls, signals, waits and what a library does with its
//! owners.

use super::finished;
use crate::{Scenario, call, make, make_object, say, tell};
use godot::classes::Node;
use godot::classes::node::ProcessMode;
use godot::prelude::*;

fn int(value: i64) -> Variant {
    value.to_variant()
}

fn real(value: f64) -> Variant {
    value.to_variant()
}

fn add(host: &mut Gd<Node>, node: &Gd<Node>) {
    host.add_child(node);
}

/// Call a method and give what it gave; a call the engine refuses gives nothing, as in a script.
fn ask(object: &mut Gd<Node>, function: &str, arguments: &[Variant]) -> Variant {
    object
        .try_call(function, arguments)
        .map_or_else(|_| Variant::nil(), |given| given)
}

pub(super) struct Basic {
    waiter: Option<Gd<Node>>,
    elapsed: f64,
    hurt: bool,
}

pub(super) fn basic(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let f = "Functions";
    tell("ADD", &[call(f, "add", &[int(2), int(3)])]);
    tell("TWICE", &[call(f, "twice", &[int(21)])]);
    let (yes, no) = (
        call(f, "choose", &[true.to_variant(), int(1), int(2)]),
        call(f, "choose", &[false.to_variant(), int(1), int(2)]),
    );
    tell("CHOOSE", &[yes, no]);
    let picks: Vec<Variant> = (0..3).map(|at| call(f, "pick", &[int(at)])).collect();
    tell("PICK", &picks);
    tell("SUM", &[call(f, "sum_to_five", &[])]);
    tell("SQUARE", &[call(f, "square", &[int(3)])]);
    tell("SCALE", &[call(f, "scale", &[int(3), real(1.5)])]);
    tell("COLLECT", &[call(f, "collect", &[int(7), int(9)])]);
    call(f, "say", &["hello from the graph".to_variant()]);
    tell("WIDE", &[call(f, "add", &[int(i64::MAX), int(1)])]);
    tell("BIG", &[call(f, "square", &[int(4_294_967_296)])]);
    tell("FOREVER", &[call(f, "forever", &[int(1)])]);
    tell("AGAIN", &[call(f, "add", &[int(1), int(1)])]);
    call(f, "type_", &[]);
    let Some(mut actor) = make_object("Actor") else {
        say(&["MISSING Actor".to_variant()]);
        return finished();
    };
    let heard = Callable::from_fn("heard", |arguments| -> Variant {
        let amount = arguments
            .first()
            .map_or_else(Variant::nil, |held| (*held).clone());
        say(&["HEARD ".to_variant(), amount]);
        Variant::nil()
    });
    actor.connect("hit", &heard);
    tell("HURT", &[actor.call("hurt", &[real(4.0)])]);
    tell("REREAD", &[actor.call("reread", &[])]);
    tell(
        "STRIKE",
        &[call(f, "strike", &[actor.to_variant(), real(1.5)])],
    );
    tell("GONE", &[call(f, "strike", &[Variant::nil(), real(1.0)])]);
    actor.free();
    let waiter = make("Actor");
    if let Some(node) = &waiter {
        add(host, node);
    }
    Box::new(Basic {
        waiter,
        elapsed: 0.0,
        hurt: false,
    })
}

impl Scenario for Basic {
    fn step(&mut self, _host: &mut Gd<Node>, delta: f64) -> bool {
        self.elapsed += delta;
        let Some(waiter) = self.waiter.as_mut() else {
            return true;
        };
        if !self.hurt && self.elapsed > 0.1 {
            self.hurt = true;
            ask(waiter, "hurt", &[real(2.5)]);
            tell("BEFORE", &[ask(waiter, "remembered", &[])]);
            self.elapsed = 0.0;
        }
        if self.hurt && self.elapsed > 0.5 {
            tell("AFTER", &[ask(waiter, "remembered", &[])]);
            return true;
        }
        false
    }
}

/// Waits that resume in order, and an owner that is freed before its wait ends.
struct Waits {
    crowd: Gd<Node>,
    doomed: Option<Gd<Node>>,
    frames: u32,
    elapsed: f64,
}

pub(super) fn waits(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(crowd), Some(doomed)) = (make("Actor"), make("Actor")) else {
        say(&["MISSING Actor".to_variant()]);
        return finished();
    };
    add(host, &crowd);
    add(host, &doomed);
    Box::new(Waits {
        crowd,
        doomed: Some(doomed),
        frames: 0,
        elapsed: 0.0,
    })
}

impl Scenario for Waits {
    fn step(&mut self, _host: &mut Gd<Node>, delta: f64) -> bool {
        self.frames += 1;
        if self.frames == 3 {
            for index in 0..17 {
                ask(&mut self.crowd, "hurt", &[real(f64::from(index))]);
            }
            if let Some(mut doomed) = self.doomed.take() {
                ask(&mut doomed, "hurt", &[real(1.0)]);
                doomed.free();
            }
        }
        if self.frames > 3 {
            self.elapsed += delta;
        }
        if self.elapsed > 0.6 {
            tell("LAST", &[ask(&mut self.crowd, "remembered", &[])]);
            return true;
        }
        false
    }
}

/// A paused tree does not advance a wait; it goes on when the tree does.
struct Paused {
    actor: Gd<Node>,
    frames: u32,
    elapsed: f64,
    released: bool,
}

pub(super) fn paused(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(mut actor) = make("Actor") else {
        say(&["MISSING Actor".to_variant()]);
        return finished();
    };
    actor.set_process_mode(ProcessMode::PAUSABLE);
    add(host, &actor);
    Box::new(Paused {
        actor,
        frames: 0,
        elapsed: 0.0,
        released: false,
    })
}

impl Scenario for Paused {
    fn step(&mut self, host: &mut Gd<Node>, delta: f64) -> bool {
        self.frames += 1;
        if self.frames == 3 {
            ask(&mut self.actor, "hurt", &[real(1.0)]);
            host.get_tree().set_pause(true);
        }
        if self.frames > 3 {
            self.elapsed += delta;
        }
        if !self.released && self.elapsed > 0.4 {
            say(&["MARK_PAUSED".to_variant()]);
            self.released = true;
            host.get_tree().set_pause(false);
            self.elapsed = 0.0;
        }
        if self.released && self.elapsed > 0.4 {
            say(&["MARK_END".to_variant()]);
            return true;
        }
        false
    }
}

pub(super) fn stack() -> Box<dyn Scenario> {
    tell("HEAVY", &[call("Functions", "heavy", &[int(1)])]);
    say(&["STILL_RUNNING".to_variant()]);
    finished()
}

/// Recursion that spreads over frames, and an echo that shouts into itself.
struct Frames {
    echo: Gd<Node>,
    frames: u32,
}

pub(super) fn frames(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(echo) = make("Echo") else {
        say(&["MISSING Echo".to_variant()]);
        return finished();
    };
    add(host, &echo);
    let f = "Functions";
    let sited = || call(f, "fault_site", &[]).to::<i64>() >= 0;
    tell("SPREAD", &[call(f, "spread", &[int(3)])]);
    tell(
        "DEEP_SPREAD",
        &[call(f, "spread", &[int(1_000_000)]), sited().to_variant()],
    );
    tell("SPREAD_AGAIN", &[call(f, "spread", &[int(2)])]);
    tell("CARRIED", &[call(f, "carried", &[int(3)])]);
    tell(
        "DEEP_CARRIED",
        &[call(f, "carried", &[int(1_000_000)]), sited().to_variant()],
    );
    tell("CARRIED_AGAIN", &[call(f, "carried", &[int(4)])]);
    Box::new(Frames { echo, frames: 0 })
}

impl Scenario for Frames {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        self.frames += 1;
        if self.frames < 3 {
            return false;
        }
        ask(&mut self.echo, "shout", &[int(1_000_000)]);
        let before = ask(&mut self.echo, "heard", &[]).to::<i64>();
        ask(&mut self.echo, "shout", &[int(3)]);
        let after = ask(&mut self.echo, "heard", &[]).to::<i64>();
        tell("ECHOED", &[int(after - before)]);
        true
    }
}

/// A value kept before two waits is the one read after them.
struct Captures {
    keeper: Gd<Node>,
    frames: u32,
}

pub(super) fn captures(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(keeper) = make("Keeper") else {
        say(&["MISSING Keeper".to_variant()]);
        return finished();
    };
    add(host, &keeper);
    Box::new(Captures { keeper, frames: 0 })
}

impl Scenario for Captures {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        self.frames += 1;
        if self.frames == 2 {
            ask(&mut self.keeper, "keep", &[]);
            ask(&mut self.keeper, "change", &[]);
        }
        if self.frames < 20 {
            return false;
        }
        let kept = ask(&mut self.keeper, "kept_value", &[]);
        let now = ask(&mut self.keeper, "value_now", &[]);
        say(&["KEPT ".to_variant(), kept, " NOW ".to_variant(), now]);
        true
    }
}

/// What a call does with a receiver that is missing, of another class or freed on the way.
struct Owners {
    short: Option<Gd<Node>>,
    frames: u32,
}

fn fault() -> Variant {
    call("Functions", "fault_kind", &[])
}

pub(super) fn owners(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(mut caller), Some(plain), Some(target), Some(doomed), Some(killer)) = (
        make("Caller"),
        make("Node"),
        make("Receiver"),
        make("Receiver"),
        make("Killer"),
    ) else {
        say(&["MISSING class".to_variant()]);
        return finished();
    };
    add(host, &caller);
    tell("NULL", &[ask(&mut caller, "ask", &[]), fault()]);
    add(host, &plain);
    ask(&mut caller, "remember", &[plain.to_variant()]);
    tell("WRONG", &[ask(&mut caller, "ask", &[]), fault()]);
    add(host, &target);
    ask(&mut caller, "remember", &[target.to_variant()]);
    let asked = ask(&mut caller, "ask", &[]);
    say(&[
        "GOOD ".to_variant(),
        asked,
        " [".to_variant(),
        fault(),
        "] ".to_variant(),
        call("Functions", "fault_site", &[]),
    ]);
    add(host, &doomed);
    ask(&mut caller, "remember", &[doomed.to_variant()]);
    doomed.free();
    tell("FREED", &[ask(&mut caller, "ask", &[]), fault()]);
    add(host, &killer);
    for way in ["leave_by_poke", "leave_by_emit"] {
        let Some(mut leaving) = make("Caller") else {
            continue;
        };
        add(host, &leaving);
        ask(&mut leaving, "remember", &[target.to_variant()]);
        // The engine will not free an object that is running a call of its own, so the method is
        // entered from here.
        let heard = Callable::from_object_method(&killer, "finish").bind(&[leaving.to_variant()]);
        let mut receiver = target.clone();
        receiver.connect("poked", &heard);
        call("Functions", way, &[leaving.to_variant()]);
        receiver.disconnect("poked", &heard);
        say(&[
            "LEFT ".to_variant(),
            leaving.is_instance_valid().to_variant(),
            " [".to_variant(),
            fault(),
            "]".to_variant(),
        ]);
    }
    Box::new(Owners {
        short: None,
        frames: 0,
    })
}

impl Scenario for Owners {
    fn step(&mut self, host: &mut Gd<Node>, _delta: f64) -> bool {
        self.frames += 1;
        if self.frames == 2
            && let (Some(mut short), Some(killer)) = (make("Caller"), make("Killer"))
        {
            add(host, &short);
            add(host, &killer);
            let heard = Callable::from_object_method(&killer, "finish").bind(&[short.to_variant()]);
            short.connect("done", &heard);
            ask(&mut short, "twice", &[]);
            self.short = Some(short);
        }
        if self.frames < 10 {
            return false;
        }
        let valid = self
            .short
            .as_ref()
            .is_some_and(|held| held.is_instance_valid());
        tell("TWICE", &[valid.to_variant()]);
        true
    }
}
