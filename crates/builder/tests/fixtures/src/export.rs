//! The consumer of the exported game: calls the generated functions, hears one signal and sees
//! a value that a later call of the same object made.

use super::{call, say};
use godot::classes::{ClassDb, INode, Node, Os};
use godot::prelude::*;

/// Seconds after which the first call is made on the waiting object, and after which it is read.
const HURT_AFTER: f64 = 0.1;
const READ_AFTER: f64 = 0.5;

#[derive(GodotClass)]
#[class(base = Node, init)]
struct ExportConsumer {
    base: Base<Node>,
    waiter: Option<Gd<Object>>,
    elapsed: f64,
    hurt: bool,
}

fn number(value: i64) -> Variant {
    value.to_variant()
}

#[godot_api]
impl INode for ExportConsumer {
    fn ready(&mut self) {
        let os = Os::singleton();
        let template = os.has_feature("template");
        let debug = os.has_feature("debug");
        say(&[
            "EXPORTED ".to_variant(),
            template.to_variant(),
            " ".to_variant(),
            debug.to_variant(),
        ]);
        say(&[
            "ADD ".to_variant(),
            call("Functions", "add", &[number(2), number(3)]),
        ]);
        say(&["SUM ".to_variant(), call("Functions", "sum_to_five", &[])]);
        say(&[
            "SQUARE ".to_variant(),
            call("Functions", "square", &[number(3)]),
        ]);
        say(&[
            "WIDE ".to_variant(),
            call("Functions", "add", &[number(i64::MAX), number(1)]),
        ]);
        say(&[
            "FAULT ".to_variant(),
            call("Functions", "fault_kind", &[]),
            " ".to_variant(),
            call("Functions", "fault_site", &[]),
        ]);
        say(&[
            "AGAIN ".to_variant(),
            call("Functions", "add", &[number(1), number(1)]),
        ]);
        say(&["CLEAN ".to_variant(), call("Functions", "fault_site", &[])]);
        let made = ClassDb::singleton().instantiate("Actor");
        let Ok(mut actor) = made.try_to::<Gd<Object>>() else {
            say(&["MISSING Actor".to_variant()]);
            return;
        };
        let heard = Callable::from_fn("heard", |arguments| -> Variant {
            let amount = arguments
                .first()
                .map_or_else(Variant::nil, |held| (*held).clone());
            say(&["HEARD ".to_variant(), amount]);
            Variant::nil()
        });
        actor.connect("hit", &heard);
        let given = actor.call("hurt", &[4.0_f64.to_variant()]);
        say(&["HURT ".to_variant(), given]);
        actor.free();
        let waiting = ClassDb::singleton().instantiate("Actor");
        if let Ok(waiter) = waiting.try_to::<Gd<Node>>() {
            self.waiter = Some(waiter.clone().upcast());
            self.base_mut().add_child(&waiter);
        }
    }

    fn process(&mut self, delta: f64) {
        self.elapsed += delta;
        let Some(waiter) = self.waiter.as_mut() else {
            return;
        };
        if !self.hurt && self.elapsed > HURT_AFTER {
            self.hurt = true;
            waiter.call("hurt", &[2.5_f64.to_variant()]);
            say(&["BEFORE ".to_variant(), waiter.call("remembered", &[])]);
            self.elapsed = 0.0;
        }
        if self.hurt && self.elapsed > READ_AFTER {
            say(&["AFTER ".to_variant(), waiter.call("remembered", &[])]);
            self.base().get_tree().quit();
        }
    }
}
