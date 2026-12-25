//! The jobs that take a while, and the controls that show a value.

use crate::ops::{ask, emit, hear, int, listen, new_node, real, text, v2};
use crate::{Scenario, say};
use godot::classes::{
    Animation, AnimationLibrary, AnimationPlayer, AudioStreamPlayer, AudioStreamWav, Label,
    LineEdit, NavigationAgent2D, NavigationPolygon, NavigationRegion2D, Node, Node2D, ProgressBar,
    Sprite2D, audio_stream_wav::Format,
};
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn wave() -> Gd<AnimationPlayer> {
    let mut held = AnimationLibrary::new_gd();
    for (name, length) in [("wave", 0.1), ("long", 5.0)] {
        let mut one = Animation::new_gd();
        one.set_length(length);
        held.add_animation(name, &one);
    }
    let mut player = AnimationPlayer::new_alloc();
    player.set_name("Player");
    player.add_animation_library("", &held);
    player
}

fn tone(seconds: f64) -> Gd<AudioStreamWav> {
    let mut held = AudioStreamWav::new_gd();
    held.set_format(Format::FORMAT_8_BITS);
    held.set_mix_rate(8000);
    let mut data = PackedByteArray::new();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a length in samples"
    )]
    data.resize((8000.0 * seconds) as usize);
    held.set_data(&data);
    held
}

type Shared = Rc<RefCell<Vec<(f64, Box<dyn FnMut()>)>>>;

struct Lasting {
    time: f64,
    at: usize,
    plan: Shared,
    body: Gd<Node2D>,
    agent: Gd<NavigationAgent2D>,
    show: Gd<Node>,
    walks: Rc<Cell<bool>>,
}

pub(super) fn lasting(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(mut show) = new_node("Show") else {
        say(&[text("MISSING Show")]);
        return Box::new(crate::Done);
    };
    host.add_child(&show);
    show.add_child(&wave());
    let mut voice = AudioStreamPlayer::new_alloc();
    voice.set_name("Voice");
    voice.set_stream(&tone(0.1));
    show.add_child(&voice);
    let mut boxed = Sprite2D::new_alloc();
    boxed.set_name("Box");
    show.add_child(&boxed);
    let mut region = NavigationRegion2D::new_alloc();
    let mut floor = NavigationPolygon::new_gd();
    let corners = [(0.0, 0.0), (400.0, 0.0), (400.0, 100.0), (0.0, 100.0)];
    floor.set_vertices(&corners.iter().map(|&(x, y)| v2(x, y)).collect());
    floor.add_polygon(&PackedInt32Array::from([0, 1, 2, 3]));
    region.set_navigation_polygon(&floor);
    host.add_child(&region);
    let mut body = Node2D::new_alloc();
    body.set_name("Body");
    body.set_position(v2(10.0, 50.0));
    show.add_child(&body);
    let mut agent = NavigationAgent2D::new_alloc();
    agent.set_name("Agent");
    agent.set_path_desired_distance(4.0);
    agent.set_target_desired_distance(4.0);
    body.add_child(&agent);
    let player = show.get_node_as::<Node>("Player");
    let target = v2(100.0, 50.0);
    say(&[
        text("EARLY "),
        ask(&show, "walk", &[agent.to_variant(), target.to_variant()]),
    ]);
    let none = [
        ask(
            &show,
            "play",
            &[
                player.to_variant(),
                text("other"),
                real(1.0),
                false.to_variant(),
            ],
        ),
        text(" "),
        ask(
            &show,
            "turn",
            &[
                boxed.to_variant(),
                NodePath::from("missing").to_variant(),
                real(1.0),
                real(1.0),
                false.to_variant(),
            ],
        ),
        text(" "),
        ask(
            &show,
            "turn",
            &[
                boxed.to_variant(),
                NodePath::from("visible").to_variant(),
                real(1.0),
                real(1.0),
                false.to_variant(),
            ],
        ),
    ];
    say(&[[text("NONE ")].as_slice(), &none].concat());
    controls(&mut show);
    let walks = Rc::new(Cell::new(true));
    let plan: Shared = Rc::new(RefCell::new(Vec::new()));
    let go = |signal: &'static str, show: &Gd<Node>| {
        let show = show.clone();
        move || emit(&show, signal, &[])
    };
    let push = |at: f64, job: Box<dyn FnMut()>| plan.borrow_mut().push((at, job));
    push(0.2, Box::new(go("go_wave", &show)));
    let (s, p) = (show.clone(), player.clone());
    push(
        0.6,
        Box::new(move || {
            ask(
                &s,
                "play",
                &[p.to_variant(), text("long"), real(1.0), false.to_variant()],
            );
        }),
    );
    let (s, p) = (show.clone(), player.clone());
    push(
        0.7,
        Box::new(move || {
            emit(&s, "go_wave", &[]);
            ask(&p, "play", &[text("long")]);
        }),
    );
    let (s, p) = (show.clone(), player.clone());
    push(
        1.0,
        Box::new(move || {
            emit(&s, "go_wave", &[]);
            ask(&p, "stop", &[]);
        }),
    );
    push(1.3, Box::new(go("go_tone", &show)));
    let (s, mut v) = (show.clone(), voice.clone());
    push(
        2.0,
        Box::new(move || {
            v.set_stream(&tone(5.0));
            emit(&s, "go_tone", &[]);
        }),
    );
    let mut v = voice.clone();
    push(2.2, Box::new(move || v.stop()));
    push(2.5, Box::new(go("go_turn", &show)));
    let b = boxed.clone();
    push(
        2.9,
        Box::new(move || {
            say(&[
                text("AT "),
                b.get_position().to_variant(),
                text(" "),
                b.get_modulate().to_variant(),
            ]);
        }),
    );
    let (s, b) = (show.clone(), boxed.clone());
    push(
        3.0,
        Box::new(move || {
            emit(&s, "go_turn", &[]);
            b.clone().free();
        }),
    );
    push(3.3, Box::new(go("go_walk", &show)));
    let (b, mut a) = (body.clone(), agent.clone());
    push(
        4.5,
        Box::new(move || {
            let near = b.get_position().distance_to(v2(100.0, 50.0)) < 8.0;
            say(&[text("BODY "), near.to_variant()]);
            a.set_target_position(v2(50.0, 50.0));
        }),
    );
    push(5.0, Box::new(go("go_far", &show)));
    // What ends the way to the far place has to be said before the walk below
    // takes the agent over and frees it.
    push(8.4, Box::new(|| say(&[text("RETAKEN")])));
    let (s, w, a) = (show.clone(), Rc::clone(&walks), agent.clone());
    push(
        8.5,
        Box::new(move || {
            emit(&s, "go_walk", &[]);
            w.set(false);
            a.clone().free();
        }),
    );
    let (s, p) = (show.clone(), player);
    push(
        8.8,
        Box::new(move || {
            emit(&s, "go_wave", &[]);
            p.clone().free();
        }),
    );
    Box::new(Lasting {
        time: 0.0,
        at: 0,
        plan,
        body,
        agent,
        show,
        walks,
    })
}

fn controls(show: &mut Gd<Node>) {
    let bar = ProgressBar::new_alloc();
    let label = Label::new_alloc();
    let line = LineEdit::new_alloc();
    show.add_child(&bar);
    show.add_child(&label);
    show.add_child(&line);
    let changes = Rc::new(Cell::new(0_i64));
    let seen = Rc::clone(&changes);
    listen(
        &bar,
        "value_changed",
        &hear("changed", move |_| seen.set(seen.get() + 1)),
    );
    for value in [30.0, 30.0, 30.0, 45.0] {
        ask(show, "value", &[bar.to_variant(), real(value)]);
    }
    ask(show, "text", &[label.to_variant(), text("Lives 3")]);
    ask(show, "text", &[label.to_variant(), text("Lives 3")]);
    ask(show, "words", &[line.to_variant(), text("Ana")]);
    say(&[
        text("SHOWN "),
        bar.get_value().to_variant(),
        text(" "),
        int(changes.get()),
        text(" "),
        label.get_text().to_variant(),
        text(" "),
        line.get_text().to_variant(),
    ]);
}

impl Scenario for Lasting {
    fn step(&mut self, _host: &mut Gd<Node>, delta: f64) -> bool {
        self.time += delta;
        loop {
            let mut plan = self.plan.borrow_mut();
            let Some((at, job)) = plan.get_mut(self.at) else {
                return self.time >= 9.2;
            };
            if self.time < *at {
                return self.time >= 9.2;
            }
            self.at += 1;
            job();
            drop(plan);
        }
    }

    fn physics(&mut self, _host: &mut Gd<Node>, delta: f64) -> bool {
        if self.walks.get() && self.time > 3.3 && self.agent.is_instance_valid() {
            let step = ask(&self.show, "head", &[self.agent.to_variant(), real(150.0)]);
            let heading = step
                .try_to::<Array<Variant>>()
                .ok()
                .and_then(|held| held.get(0));
            if let Some(heading) = heading.and_then(|held| held.try_to::<Vector2>().ok()) {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the engine's vectors are single precision"
                )]
                let moved = self.body.get_position() + heading * delta as f32;
                self.body.set_position(moved);
            }
        }
        false
    }
}
