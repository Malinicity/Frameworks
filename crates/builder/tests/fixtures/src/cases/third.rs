//! Cases of the native tests about numbers, gates, refused emissions and shared producers, and
//! the main scene of a project of its own.

use super::finished;
use crate::{Scenario, call, make, make_object, say, tell};
use godot::classes::{INode, Node};
use godot::prelude::*;

fn int(value: i64) -> Variant {
    value.to_variant()
}

fn real(value: f64) -> Variant {
    value.to_variant()
}

fn fault() -> Variant {
    call("Functions", "fault_kind", &[])
}

fn ask(object: &mut Gd<Node>, function: &str, arguments: &[Variant]) -> Variant {
    object
        .try_call(function, arguments)
        .map_or_else(|_| Variant::nil(), |given| given)
}

fn show(label: &str, function: &str, arguments: &[Variant]) {
    say(&[
        label.to_variant(),
        " ".to_variant(),
        call("Functions", function, arguments),
        " [".to_variant(),
        fault(),
        "]".to_variant(),
    ]);
}

/// The main scene of a project that is not a generated game: a node that calls the library.
#[derive(GodotClass)]
#[class(base = Node, init)]
struct OwnMain {
    base: Base<Node>,
}

#[godot_api]
impl INode for OwnMain {
    fn ready(&mut self) {
        tell(
            "MAIN ADD",
            &[call("Functions", "add", &[int(42 - 2), int(2)])],
        );
        if let Some(mut actor) = make("Actor") {
            self.base_mut().add_child(&actor);
            tell("MAIN HURT", &[ask(&mut actor, "hurt", &[real(2.0)])]);
        }
        self.base().get_tree().quit();
    }
}

pub(super) fn numbers() -> Box<dyn Scenario> {
    let low = i64::MIN;
    show("DIV", "divide", &[int(-7), int(2)]);
    show("REM", "rest", &[int(-7), int(2)]);
    show("DIVZERO", "divide", &[int(7), int(0)]);
    show("REMZERO", "rest", &[int(7), int(0)]);
    show("MINDIV", "divide", &[int(low), int(-1)]);
    show("MINREM", "rest", &[int(low), int(-1)]);
    show("OR_ZERO", "divide_or", &[int(7), int(0), int(1)]);
    show("OR_REAL", "divide_or", &[int(7), int(2), int(1)]);
    show("OR_MIN", "divide_or", &[int(low), int(-1), int(1)]);
    show("RATIO", "ratio", &[real(3.0), real(2.0)]);
    show("RATIO_ZERO", "ratio", &[real(1.0), real(0.0)]);
    show("RATIO_NEGZERO", "ratio", &[real(1.0), real(-0.0)]);
    show("RATIO_NOTHING", "ratio", &[real(0.0), real(0.0)]);
    show("RATIO_WIDE", "ratio", &[real(1.0e308), real(0.01)]);
    show("TRUNC", "truncate", &[real(-1.9)]);
    show("FLOOR", "floor", &[real(-1.9)]);
    show("CEIL", "ceiling", &[real(-1.9)]);
    show("ROUND_UP", "round", &[real(2.5)]);
    show("ROUND_DOWN", "round", &[real(-2.5)]);
    show("TRUNC_NEGZERO", "truncate", &[real(-0.0)]);
    show("TRUNC_HUGE", "truncate", &[real(9.3e18)]);
    show("FLOOR_HUGE", "floor", &[real(-9.3e18)]);
    show(
        "EDGE_BELOW",
        "truncate",
        &[real(9_223_372_036_854_774_784.0)],
    );
    show("EDGE", "truncate", &[real(9_223_372_036_854_775_808.0)]);
    show(
        "EDGE_LOW",
        "truncate",
        &[real(-9_223_372_036_854_775_808.0)],
    );
    show("GUARD_ZERO", "guarded", &[int(7), int(0)]);
    show("GUARD_REAL", "guarded", &[int(7), int(2)]);
    show("LENIENT_ZERO", "lenient", &[int(0)]);
    show("LENIENT_FIVE", "lenient", &[int(2)]);
    show("LENIENT_NO", "lenient", &[int(3)]);
    show("STRICT_ZERO", "strict", &[int(0)]);
    show("STRICT_FIVE", "strict", &[int(2)]);
    show("STRICT_NO", "strict", &[int(3)]);
    finished()
}

/// A gate that is knocked at, released, cancelled and freed in turn.
struct Gate {
    gate: Option<Gd<Node>>,
    step: u32,
}

pub(super) fn gate(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(gate) = make("Gate") else {
        say(&["MISSING Gate".to_variant()]);
        return finished();
    };
    host.add_child(&gate);
    Box::new(Gate {
        gate: Some(gate),
        step: 0,
    })
}

impl Scenario for Gate {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        self.step += 1;
        if self.step == 12 {
            say(&["END".to_variant()]);
        }
        let Some(gate) = self.gate.as_mut() else {
            return self.step > 13;
        };
        match self.step {
            1 => {
                ask(gate, "knock", &[]);
                ask(gate, "knock", &[]);
            }
            2 => {
                say(&["RELEASE_TWICE".to_variant()]);
                ask(gate, "release", &[]);
                ask(gate, "release", &[]);
            }
            5 => {
                say(&["CANCEL".to_variant()]);
                ask(gate, "knock", &[]);
                ask(gate, "drop_all", &[]);
                ask(gate, "release", &[]);
            }
            8 => {
                say(&["SAME_STEP".to_variant()]);
                ask(gate, "knock_open", &[]);
            }
            10 => {
                say(&["OWNER_FREED".to_variant()]);
                ask(gate, "knock", &[]);
                if let Some(freed) = self.gate.take() {
                    freed.free();
                }
            }
            _ => {}
        }
        self.step > 13
    }
}

/// An emission the engine refuses, and one whose listener frees the emitter.
pub(super) fn refused() -> Box<dyn Scenario> {
    let (Some(mut actor), Some(killer)) = (make_object("Actor"), make("Killer")) else {
        say(&["MISSING Actor or Killer".to_variant()]);
        return finished();
    };
    let kill = Callable::from_object_method(&killer, "kill").bind(&[actor.to_variant()]);
    actor.connect("hit", &kill);
    let gone = actor.call("hurt", &[real(4.0)]);
    say(&[
        "GONE ".to_variant(),
        gone,
        " [".to_variant(),
        fault(),
        "] ".to_variant(),
        actor.is_instance_valid().to_variant(),
    ]);
    if let Some(mut other) = make_object("Actor") {
        other.set_block_signals(true);
        let blocked = other.call("hurt", &[real(4.0)]);
        say(&[
            "BLOCKED ".to_variant(),
            blocked,
            " [".to_variant(),
            fault(),
            "]".to_variant(),
        ]);
        other.set_block_signals(false);
        let after = other.call("hurt", &[real(1.0)]);
        say(&[
            "AFTER ".to_variant(),
            after,
            " [".to_variant(),
            fault(),
            "]".to_variant(),
        ]);
    }
    finished()
}

/// Producers shared with a side, in every nesting the corpus has.
pub(super) fn shared() -> Box<dyn Scenario> {
    let f = "Functions";
    for flag in [true, false] {
        tell("CASE side", &[call(f, "side_only", &[flag.to_variant()])]);
        tell(
            "CASE shared",
            &[call(f, "shared_choice", &[flag.to_variant()])],
        );
    }
    for outer in [true, false] {
        for inner in [true, false] {
            let given = call(
                f,
                "nested_choice",
                &[outer.to_variant(), inner.to_variant()],
            );
            tell("CASE nested", &[given]);
        }
    }
    tell("CASE looped", &[call(f, "looped_choice", &[])]);
    for flag in [true, false] {
        tell(
            "CASE macro",
            &[call(f, "macro_choice", &[flag.to_variant()])],
        );
    }
    finished()
}
