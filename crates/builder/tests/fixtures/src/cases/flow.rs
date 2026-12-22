//! Execution that goes the way and the times the author said, and an interface that follows.

use crate::ops::{ask, emit, get, hear, int, listen, new_node, put, real, text};
use crate::plan::Plan;
use crate::{Done, Scenario, say};
use godot::classes::{Control, InputEventJoypadButton, InputEventKey, InputMap, Node, Window};
use godot::global::{JoyButton, Key};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Heard = Rc<RefCell<Vec<i64>>>;

fn listen_to(node: &Gd<Node>, heard: &Heard) {
    let into = Rc::clone(heard);
    listen(
        node,
        "said",
        &hear("said", move |arguments| {
            if let Some(Ok(n)) = arguments.first().map(|held| held.try_to::<i64>()) {
                into.borrow_mut().push(n);
            }
        }),
    );
}

/// What was said while `asked` ran.
fn told(heard: &Heard, asked: impl FnOnce()) -> Array<i64> {
    heard.borrow_mut().clear();
    asked();
    heard.borrow().iter().copied().collect()
}

fn say_list(label: &str, held: &Array<i64>) {
    say(&[text(label), held.to_variant()]);
}

pub(super) fn flow(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(flows), Some(other)) = (new_node("Flows"), new_node("Flows")) else {
        say(&[text("MISSING Flows")]);
        return Box::new(Done);
    };
    host.add_child(&flows);
    host.add_child(&other);
    let heard: Heard = Rc::new(RefCell::new(Vec::new()));
    for held in [&flows, &other] {
        listen_to(held, &heard);
    }
    let call = |name: &'static str, arguments: Vec<Variant>| {
        let flows = flows.clone();
        move || {
            ask(&flows, name, &arguments);
        }
    };
    say_list("SEQUENCE ", &told(&heard, call("in_order", vec![])));
    for last in [0, 1, 3] {
        let held = told(&heard, call("range_up", vec![int(0), int(last), int(1)]));
        say(&[text("RANGE "), int(last), text(" "), held.to_variant()]);
    }
    say_list(
        "DOWN ",
        &told(&heard, call("range_up", vec![int(5), int(0), int(-2)])),
    );
    let edge = call("range_up", vec![int(i64::MAX - 2), int(i64::MAX), int(5)]);
    say_list("EDGE ", &told(&heard, edge));
    say_list("NESTED ", &told(&heard, call("nested", vec![])));
    say_list("SKIPS ", &told(&heard, call("skips", vec![])));
    say_list("WHILE ", &told(&heard, call("while_less", vec![])));
    say_list("EACH ", &told(&heard, call("each_item", vec![])));
    let b = told(&heard, call("chosen", vec![text("b")]));
    let z = told(&heard, call("chosen", vec![text("z")]));
    say(&[text("SWITCH "), b.to_variant(), z.to_variant()]);
    let once = told(&heard, || {
        for held in [&flows, &flows, &other, &flows] {
            ask(held, "once", &[false.to_variant()]);
        }
        ask(&flows, "once", &[true.to_variant()]);
        ask(&flows, "once", &[false.to_variant()]);
    });
    say_list("ONCE ", &once);
    let repeat = |name: &'static str, times: u32, arguments: Vec<Variant>| {
        let flows = flows.clone();
        move || {
            for _ in 0..times {
                ask(&flows, name, &arguments);
            }
        }
    };
    say_list("TIMES ", &told(&heard, repeat("times", 4, vec![])));
    say_list("FLIP ", &told(&heard, repeat("flip", 3, vec![])));
    say_list(
        "MULTI ",
        &told(
            &heard,
            repeat("multi", 5, vec![false.to_variant(), false.to_variant()]),
        ),
    );
    if let Some(many) = new_node("Flows") {
        listen_to(&many, &heard);
        let all = told(&heard, || {
            for _ in 0..6 {
                ask(&many, "multi", &[true.to_variant(), true.to_variant()]);
            }
        });
        let mut values: Vec<i64> = all.iter_shared().collect();
        let cut = 3.min(values.len());
        let (first, second) = values.split_at_mut(cut);
        first.sort_unstable();
        second.sort_unstable();
        let (first, second): (Array<i64>, Array<i64>) = (
            first.iter().copied().collect(),
            second.iter().copied().collect(),
        );
        say(&[
            text("RANDOM "),
            first.to_variant(),
            text(" "),
            second.to_variant(),
        ]);
        many.free();
    }
    let gate = told(&heard, || {
        for way in [0, 2, 0, 1, 0, 3, 0, 3, 0] {
            ask(&flows, "gate", &[int(way)]);
        }
    });
    say_list("GATE ", &gate);
    say_list("USES ", &told(&heard, repeat("each_use", 3, vec![])));
    ask(&flows, "certain", &[true.to_variant()]);
    ask(&flows, "certain", &[false.to_variant()]);
    ask(&flows, "range_up", &[int(0), int(5), int(0)]);
    let list = |heard: &Heard| -> Array<i64> { heard.borrow().iter().copied().collect() };
    Plan::new()
        .frames(1)
        .run({
            let (flows, heard, list) = (flows.clone(), Rc::clone(&heard), list);
            move |_| {
                heard.borrow_mut().clear();
                emit(&flows, "go", &[]);
                say_list("BEFORE ", &list(&heard));
            }
        })
        .seconds(0.4)
        .run({
            let heard = Rc::clone(&heard);
            move |_| {
                say_list("WAITED ", &list(&heard));
                heard.borrow_mut().clear();
            }
        })
        .run({
            let flows = flows.clone();
            move |_| emit(&flows, "poke", &[])
        })
        .seconds(0.02)
        .run({
            let flows = flows.clone();
            move |_| emit(&flows, "poke", &[])
        })
        .seconds(0.02)
        .run({
            let flows = flows.clone();
            move |_| emit(&flows, "poke", &[])
        })
        .seconds(0.02)
        .run({
            let heard = Rc::clone(&heard);
            move |_| say_list("QUIET ", &list(&heard))
        })
        .seconds(0.4)
        .run({
            let heard = Rc::clone(&heard);
            let flows = flows.clone();
            move |_| {
                say_list("SETTLED ", &list(&heard));
                heard.borrow_mut().clear();
                emit(&flows, "doze", &[]);
                say_list("CALLED ", &list(&heard));
            }
        })
        .seconds(0.4)
        .run({
            let heard = Rc::clone(&heard);
            let (flows, other) = (flows.clone(), other.clone());
            move |_| {
                let has = ask(&flows, "has_method", &[text("dwell")]);
                say(&[
                    text("CAME BACK "),
                    list(&heard).to_variant(),
                    text(" "),
                    has,
                ]);
                ask(&flows, "queue_free", &[]);
                ask(&other, "queue_free", &[]);
            }
        })
        .frames(1)
        .over()
        .begin(host)
}

fn tap(event: &Gd<godot::classes::InputEvent>) {
    for pressed in [true, false] {
        let held = event.duplicate_resource();
        put(&held, "pressed", pressed.to_variant());
        let mut input = godot::classes::Input::singleton();
        input.parse_input_event(&held);
        input.flush_buffered_events();
    }
}

fn key(code: Key) {
    let mut event = InputEventKey::new_gd();
    event.set_keycode(code);
    event.set_physical_keycode(code);
    tap(&event.upcast());
}

fn pad(button: JoyButton) {
    let mut event = InputEventJoypadButton::new_gd();
    event.set_button_index(button);
    tap(&event.upcast());
}

pub(super) fn interface(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let mut accepts = InputEventJoypadButton::new_gd();
    accepts.set_button_index(JoyButton::A);
    InputMap::singleton().action_add_event("ui_accept", &accepts);
    let Ok(mut window) = host.clone().try_cast::<Window>() else {
        say(&[text("MISSING window")]);
        return Box::new(Done);
    };
    window.set_size(Vector2i::new(400, 300));
    let (Some(health), Some(first), Some(second)) =
        (new_node("Health"), new_node("Bar"), new_node("Bar"))
    else {
        say(&[text("MISSING Health or Bar")]);
        return Box::new(Done);
    };
    host.add_child(&health);
    let bars = [first, second];
    for bar in &bars {
        if let Ok(mut control) = bar.clone().try_cast::<Control>() {
            control.set_anchors_preset(godot::classes::control::LayoutPreset::TOP_WIDE);
        }
        ask(bar, "follow", &[health.to_variant()]);
        host.add_child(bar);
    }
    ask(&health, "hurt", &[real(30.0)]);
    say(&[
        text("BARS "),
        get(&bars[0], "value"),
        text(" "),
        get(&bars[1], "value"),
    ]);
    // One goes: the other keeps following, and nobody asks for the first.
    bars[0].clone().free();
    ask(&health, "hurt", &[real(20.0)]);
    let followers =
        ask(&health, "get_signal_connection_list", &[text("changed")]).call("size", &[]);
    say(&[text("LEFT "), get(&bars[1], "value"), text(" "), followers]);
    ask(&health, "hurt", &[real(500.0)]);
    say(&[text("FLOOR "), get(&bars[1], "value")]);
    let taken: Rc<RefCell<Array<Variant>>> = Rc::new(RefCell::new(Array::new()));
    let Some(menu) = new_node("VBoxContainer") else {
        return Box::new(Done);
    };
    for name in ["Play", "Options", "Quit"] {
        let Some(choice) = new_node("Choice") else {
            continue;
        };
        put(&choice, "text", text(name));
        put(&choice, "first", (name == "Play").to_variant());
        let into = Rc::clone(&taken);
        listen(
            &choice,
            "chosen",
            &hear("chosen", move |arguments| {
                if let Some(what) = arguments.first() {
                    into.borrow_mut().push(*what);
                }
            }),
        );
        menu.clone().add_child(&choice);
    }
    host.add_child(&menu);
    let (bar, wider) = (bars[1].clone(), window.clone());
    let (reopened, freed) = (menu.clone(), menu.clone());
    Plan::new()
        .frames(2)
        .run({
            let (window, taken) = (window.clone(), Rc::clone(&taken));
            move |_| {
                let owner = window.gui_get_focus_owner();
                say(&[
                    text("FOCUS "),
                    owner.map_or_else(Variant::nil, |held| get(&held, "text")),
                ]);
                key(Key::ENTER);
                key(Key::DOWN);
                key(Key::SPACE);
                pad(JoyButton::DPAD_DOWN);
                pad(JoyButton::A);
                pad(JoyButton::DPAD_UP);
                pad(JoyButton::A);
                say(&[text("TAKEN "), taken.borrow().to_variant()]);
            }
        })
        .run(move |_| {
            // The bar hears that the window is another size.
            let mut window = wider.clone();
            window.set_size(Vector2i::new(640, 300));
        })
        .frames(1)
        .run({
            let (taken, reopened) = (Rc::clone(&taken), reopened);
            move |_| {
                say(&[text("WIDER "), get(&bar, "wide")]);
                // A choice frees its menu while it is being taken.
                *taken.borrow_mut() = Array::new();
                if let Some(first) = reopened.get_child(0) {
                    let doomed = reopened.clone();
                    listen(
                        &first,
                        "chosen",
                        &hear("close", move |_| doomed.clone().queue_free()),
                    );
                    ask(&first, "grab_focus", &[]);
                }
                key(Key::ENTER);
            }
        })
        .frames(1)
        .run({
            let (taken, window) = (Rc::clone(&taken), window);
            move |_| {
                key(Key::ENTER);
                let owner = window.gui_get_focus_owner();
                say(&[
                    text("CLOSED "),
                    taken.borrow().to_variant(),
                    text(" "),
                    freed.is_instance_valid().to_variant(),
                    text(" "),
                    owner.map_or_else(Variant::nil, |held| held.to_variant()),
                ]);
            }
        })
        .over()
        .begin(host)
}

pub(super) fn spoken(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let mut spanish = godot::classes::Translation::new_gd();
    spanish.set_locale("es");
    spanish.add_message("Play", "Jugar");
    let mut server = godot::classes::TranslationServer::singleton();
    server.add_translation(&spanish);
    let Some(sign) = new_node("Sign") else {
        say(&[text("MISSING Sign")]);
        return Box::new(Done);
    };
    host.add_child(&sign);
    for locale in ["es", "en"] {
        server.set_locale(locale);
        ask(&sign, "show_words", &[]);
        say(&[text("SIGN "), get(&sign, "text")]);
    }
    Box::new(Done)
}
