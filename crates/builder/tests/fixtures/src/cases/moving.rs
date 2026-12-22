//! Timelines that pass each moment once and in order, and a table read by its names.

use crate::ops::{ask, emit, hear, listen, new_node, real, text};
use crate::plan::Plan;
use crate::{Done, Scenario, say};
use godot::classes::{Engine, Node};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Said = Rc<RefCell<Vec<String>>>;
type Row = (&'static str, Box<dyn FnMut()>);

struct Rows {
    said: Said,
    rows: Vec<Row>,
    row: usize,
    named: &'static str,
}

fn tell(show: &Gd<Node>, what: &'static str) -> Box<dyn FnMut()> {
    let show = show.clone();
    Box::new(move || emit(&show, what, &[]))
}

fn set(show: &Gd<Node>, signal: &'static str, value: f64) -> Box<dyn FnMut()> {
    let show = show.clone();
    Box::new(move || emit(&show, signal, &[real(value)]))
}

fn both(first: Box<dyn FnMut()>, second: Box<dyn FnMut()>) -> Box<dyn FnMut()> {
    let (mut first, mut second) = (first, second);
    Box::new(move || {
        first();
        second();
    })
}

pub(super) fn moving(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let mut engine = Engine::singleton();
    engine.set_physics_ticks_per_second(64);
    engine.set_max_physics_steps_per_frame(1);
    engine.set_time_scale(16.0);
    let Some(show) = new_node("Show") else {
        say(&[text("MISSING Show")]);
        return Box::new(Done);
    };
    let said: Said = Rc::new(RefCell::new(Vec::new()));
    for name in ["once", "turning"] {
        let into = Rc::clone(&said);
        let passed = hear("passed", move |arguments| {
            let what = arguments
                .first()
                .map_or_else(String::new, |held| held.stringify().to_string());
            into.borrow_mut().push(what);
        });
        listen(&show, &[name, "_passed"].concat(), &passed);
        let into = Rc::clone(&said);
        let moved = hear("moved", move |arguments| {
            let part = |at: usize| {
                arguments
                    .get(at)
                    .map_or_else(String::new, |held| held.stringify().to_string())
            };
            into.borrow_mut()
                .push([part(0), "=".into(), part(1)].concat());
        });
        listen(&show, &[name, "_moved"].concat(), &moved);
        let into = Rc::clone(&said);
        let done = hear("done", move |_| into.borrow_mut().push("end".into()));
        listen(&show, &[name, "_done"].concat(), &done);
    }
    host.add_child(&show);
    let nothing = || -> Box<dyn FnMut()> { Box::new(|| ()) };
    let freed = {
        let show = show.clone();
        Box::new(move || {
            let doomed = show.clone();
            let free = hear("free", move |_| {
                ask(&doomed, "queue_free", &[]);
            });
            listen(&show, "turning_moved", &free);
        })
    };
    let rows: Vec<Row> = vec![
        ("untold", nothing()),
        ("play", tell(&show, "once_play")),
        ("on", nothing()),
        ("on", nothing()),
        ("on", nothing()),
        ("over", nothing()),
        ("play again", tell(&show, "once_play")),
        ("back", tell(&show, "once_reverse")),
        ("on", nothing()),
        ("turn", tell(&show, "once_play")),
        ("jump", set(&show, "once_set_time", 0.5)),
        ("stop", tell(&show, "once_stop")),
        (
            "whole",
            both(
                set(&show, "once_set_rate", 8.0),
                tell(&show, "once_play_from_start"),
            ),
        ),
        ("whole back", tell(&show, "once_reverse_from_end")),
        ("wrong", set(&show, "once_set_rate", -1.0)),
        (
            "none",
            both(
                set(&show, "once_set_rate", 0.0),
                tell(&show, "once_play_from_start"),
            ),
        ),
        (
            "loop",
            both(
                set(&show, "turning_set_rate", 3.0),
                tell(&show, "turning_play"),
            ),
        ),
        ("loop", nothing()),
        ("two turns", set(&show, "turning_set_rate", 9.0)),
        (
            "loop back",
            both(
                set(&show, "turning_set_rate", 4.0),
                tell(&show, "turning_reverse"),
            ),
        ),
        ("freed", freed),
        ("gone", nothing()),
    ];
    Box::new(Rows {
        said,
        rows,
        row: 0,
        named: "",
    })
}

impl Scenario for Rows {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        false
    }

    fn physics(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        if self.row > 0 {
            let said = self.said.borrow().join(" ");
            say(&[text(self.named), text(": "), text(&said)]);
        }
        self.said.borrow_mut().clear();
        let Some((named, job)) = self.rows.get_mut(self.row) else {
            return true;
        };
        self.named = named;
        job();
        self.row += 1;
        false
    }
}

pub(super) fn held(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(show) = new_node("Child") else {
        say(&[text("MISSING Child")]);
        return Box::new(Done);
    };
    let told = hear("told", |arguments| {
        let part = |at: usize| {
            arguments
                .get(at)
                .map_or_else(Variant::nil, |held| (*held).clone())
        };
        say(&[text("AT "), part(0), text(" "), part(1), text(" "), part(2)]);
    });
    listen(&show, "told", &told);
    listen(&show, "over", &hear("over", |_| say(&[text("OVER")])));
    host.add_child(&show);
    for name in ["sword", "Ñandú", "row 70", "other", ""] {
        say(&[text(name), text(": "), ask(&show, "find", &[text(name)])]);
    }
    let all = ask(&show, "all", &[]);
    let part = |at: i64| all.call("get", &[crate::ops::int(at)]);
    say(&[
        all.call("size", &[]),
        text(" "),
        part(0),
        text(" "),
        part(1),
    ]);
    Plan::new().seconds(0.2).over().begin(host)
}
