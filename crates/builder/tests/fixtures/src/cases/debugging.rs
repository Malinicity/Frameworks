//! Cases for the tests of the debugger: games that print, call the library and wait, so that a
//! session can stop them where the generated code says.

use crate::ops::{ask, int, new_node, real, text};
use crate::plan::Plan;
use crate::{Done, Scenario, call, say};
use godot::classes::{Node, Os};
use godot::prelude::*;

fn missing(name: &str) -> Box<dyn Scenario> {
    say(&[text("MISSING "), text(name)]);
    Box::new(Done)
}

pub(super) fn speak() -> Box<dyn Scenario> {
    say(&[text("BEFORE_SAY")]);
    call("Functions", "say", &[text("hello from the graph")]);
    say(&[text("AFTER_SAY")]);
    Box::new(Done)
}

pub(super) fn strike(times: usize) -> Box<dyn Scenario> {
    let Some(actor) = new_node("Actor") else {
        return missing("Actor");
    };
    for _ in 0..times {
        say(&[
            text("LEFT "),
            call("Functions", "strike", &[actor.to_variant(), real(2.0)]),
        ]);
    }
    Box::new(Done)
}

pub(super) fn twice() -> Box<dyn Scenario> {
    say(&[text("GOT "), call("Functions", "twice", &[int(21)])]);
    Box::new(Done)
}

pub(super) fn slow() -> Box<dyn Scenario> {
    for _ in 0..40 {
        Os::singleton().delay_msec(100);
    }
    say(&[text("SLOW_DONE")]);
    Box::new(Done)
}

pub(super) fn repeating() -> Box<dyn Scenario> {
    for _ in 0..200 {
        call("Functions", "say", &[text("again")]);
        Os::singleton().delay_msec(100);
    }
    say(&[text("REPEATED")]);
    Box::new(Done)
}

pub(super) fn add() -> Box<dyn Scenario> {
    say(&[text("ADD "), call("Functions", "add", &[int(2), int(3)])]);
    Box::new(Done)
}

/// One actor, or two, that are hurt on the frames the debugger is asked to stop on.
pub(super) fn actors(host: &mut Gd<Node>, twins: bool) -> Box<dyn Scenario> {
    let Some(first) = new_node("Actor") else {
        return missing("Actor");
    };
    host.add_child(&first);
    if !twins {
        say(&[text("ACTOR "), int(first.instance_id().to_i64())]);
        return Plan::new()
            .frames(3)
            .run(move |_| {
                ask(&first, "hurt", &[real(1.0)]);
            })
            .frames(4)
            .over()
            .begin(host);
    }
    let Some(second) = new_node("Actor") else {
        return missing("Actor");
    };
    host.add_child(&second);
    say(&[
        text("TWINS "),
        int(first.instance_id().to_i64()),
        text(" "),
        int(second.instance_id().to_i64()),
    ]);
    Plan::new()
        .frames(3)
        .run(move |_| {
            ask(&first, "hurt", &[real(1.0)]);
        })
        .frames(1)
        .run(move |_| {
            ask(&second, "hurt", &[real(1.0)]);
        })
        .frames(3)
        .over()
        .begin(host)
}
