//! Cases of the native tests about what the library says of a call, and when things run.

use super::finished;
use crate::{Scenario, call, make, make_object, say, tell};
use godot::classes::node::ProcessMode;
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

fn int(value: i64) -> Variant {
    value.to_variant()
}

fn real(value: f64) -> Variant {
    value.to_variant()
}

fn fault() -> Variant {
    call("Functions", "fault_kind", &[])
}

fn sited() -> Variant {
    (call("Functions", "fault_site", &[]).to::<i64>() >= 0).to_variant()
}

/// Call a method; a call the engine refuses gives nothing.
fn ask(object: &mut Gd<Node>, function: &str, arguments: &[Variant]) -> Variant {
    object
        .try_call(function, arguments)
        .map_or_else(|_| Variant::nil(), |given| given)
}

fn missing(class: &str) -> Box<dyn Scenario> {
    say(&["MISSING ".to_variant(), class.to_variant()]);
    finished()
}

/// A line of a label, a value, and what the library says went wrong, as `LABEL value [kind]`.
fn line(label: &str, value: Variant) {
    say(&[
        label.to_variant(),
        " ".to_variant(),
        value,
        " [".to_variant(),
        fault(),
        "]".to_variant(),
    ]);
}

struct Reports {
    failing: Gd<Node>,
    done: bool,
}

pub(super) fn reports(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(failing) = make("Failing") else {
        return missing("Failing");
    };
    host.add_child(&failing);
    Box::new(Reports {
        failing,
        done: false,
    })
}

impl Scenario for Reports {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        if self.done {
            return true;
        }
        self.done = true;
        let f = "Functions";
        line("ZERO", call(f, "shade_of", &[int(0)]));
        say(&[
            "BAD ".to_variant(),
            call(f, "shade_of", &[int(99)]),
            " ".to_variant(),
            fault(),
            " ".to_variant(),
            sited(),
        ]);
        say(&[
            "AGAIN ".to_variant(),
            call(f, "shade_of", &[int(1)]),
            " [".to_variant(),
            fault(),
            "] ".to_variant(),
            call(f, "fault_site", &[]),
        ]);
        ask(&mut self.failing, "announce", &[]);
        let kind = fault();
        let site = call(f, "fault_site", &[]);
        let counted = ask(&mut self.failing, "counted", &[]);
        say(&[
            "ANNOUNCED [".to_variant(),
            kind,
            "] ".to_variant(),
            site,
            " ".to_variant(),
            counted,
        ]);
        let heard = Rc::new(Cell::new(0_i64));
        let seen = Rc::clone(&heard);
        let listener = Callable::from_fn("quiet", move |_| -> Variant {
            seen.set(seen.get() + 1);
            Variant::nil()
        });
        self.failing.connect("quiet", &listener);
        ask(&mut self.failing, "announce_then_fail", &[]);
        say(&[
            "THEN ".to_variant(),
            fault(),
            " ".to_variant(),
            sited(),
            " ".to_variant(),
            int(heard.get()),
        ]);
        true
    }
}

/// A node of the test that says each time the tree processes it.
#[derive(GodotClass)]
#[class(base = Node, init)]
struct Step {
    base: Base<Node>,
}

#[godot_api]
impl INode for Step {
    fn process(&mut self, _delta: f64) {
        say(&["PASS".to_variant()]);
    }
}

struct Order {
    order: Gd<Node>,
    frames: u32,
}

pub(super) fn order(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let mut step = Step::new_alloc();
    step.set_process_priority(-1);
    step.set_process_mode(ProcessMode::ALWAYS);
    host.add_child(&step.upcast::<Node>());
    let Some(order) = make("Order") else {
        return missing("Order");
    };
    host.add_child(&order);
    Box::new(Order { order, frames: 0 })
}

impl Scenario for Order {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        self.frames += 1;
        if self.frames == 2 {
            ask(&mut self.order, "start", &[]);
        }
        if self.frames == 4 {
            ask(&mut self.order, "opened", &[]);
        }
        self.frames > 10
    }
}

pub(super) fn below() -> Box<dyn Scenario> {
    let Some(mut below) = make_object("Below") else {
        return missing("Below");
    };
    tell("BELOW", &[below.call("drop_lift", &[])]);
    below.free();
    finished()
}

pub(super) fn boundary() -> Box<dyn Scenario> {
    let f = "Functions";
    say(&[
        "ROOM ".to_variant(),
        call(f, "descend", &[int(1022)]),
        " [".to_variant(),
        fault(),
        "]".to_variant(),
    ]);
    say(&[
        "EDGE ".to_variant(),
        call(f, "descend", &[int(1023)]),
        " [".to_variant(),
        fault(),
        "] ".to_variant(),
        sited(),
    ]);
    line("SHALLOW", call(f, "descend", &[int(5)]));
    line("NAN", call(f, "scale", &[int(3), real(f64::NAN)]));
    let tenth = call(f, "scale", &[int(1), real(0.1)]).to::<f64>().to_bits() == 0.1_f64.to_bits();
    line("TENTH", tenth.to_variant());
    line("WIDE", call(f, "scale", &[int(3), real(1.0e308)]));
    line("INF", call(f, "scale", &[int(3), real(f64::INFINITY)]));
    line("ZERO", call(f, "scale", &[int(0), real(1.5)]));
    line("BIG", call(f, "square", &[int(4_294_967_296)]));
    line("PLAIN", call(f, "square", &[int(3)]));
    finished()
}

struct Stages {
    actor: Gd<Node>,
    frames: u32,
}

pub(super) fn stages(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(actor) = make("Actor") else {
        return missing("Actor");
    };
    host.add_child(&actor);
    Box::new(Stages { actor, frames: 0 })
}

impl Scenario for Stages {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        self.frames += 1;
        tell("FRAME", &[int(i64::from(self.frames))]);
        if self.frames == 3 {
            ask(&mut self.actor, "pulse", &[]);
        }
        self.frames > 12
    }
}

pub(super) fn reentry(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(mut actor) = make("Actor") else {
        return missing("Actor");
    };
    let again = Rc::new(Cell::new(true));
    let inner = actor.clone();
    let first = Callable::from_fn("first", move |arguments| -> Variant {
        let amount = arguments
            .first()
            .map_or_else(Variant::nil, |held| (*held).clone());
        tell("FIRST", &[amount]);
        if again.get() {
            again.set(false);
            let mut actor = inner.clone();
            tell("INNER", &[ask(&mut actor, "hurt", &[real(1.0)])]);
        }
        Variant::nil()
    });
    let second = Callable::from_fn("second", |arguments| -> Variant {
        let amount = arguments
            .first()
            .map_or_else(Variant::nil, |held| (*held).clone());
        tell("SECOND", &[amount]);
        Variant::nil()
    });
    actor.connect("hit", &first);
    actor.connect("hit", &second);
    tell("OUTER", &[ask(&mut actor, "hurt", &[real(4.0)])]);
    host.add_child(&actor);
    host.remove_child(&actor);
    host.add_child(&actor);
    tell("READY_AGAIN", &[ask(&mut actor, "hurt", &[real(1.0)])]);
    finished()
}

/// Each phrase of the library as hex, for as many as the test wrote, then the size of them all.
pub(super) fn terms(count: usize) -> Box<dyn Scenario> {
    for at in 0..count {
        let function = ["say_", &at.to_string()].concat();
        let said = call("Functions", &function, &[]).stringify();
        let hex = said.to_utf8_buffer().hex_encode();
        say(&[
            "SAY ".to_variant(),
            int(i64::try_from(at).map_or(-1, |held| held)),
            " ".to_variant(),
            hex.to_variant(),
            ".".to_variant(),
        ]);
    }
    tell("SIZED", &[call("Functions", "sized", &[])]);
    finished()
}
