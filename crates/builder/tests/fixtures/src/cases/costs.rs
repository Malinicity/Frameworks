//! What generated classes cost in a running game against the same classes written by hand in the
//! same library: each tick, a list, calls to the engine, and what is left after a scene is made
//! and freed many times.

#[path = "../../../engine/costs_rank.rs"]
mod rank;

use crate::ops::{ask, int, new_node, put, real, text, v2};
use crate::plan::Plan;
use crate::{Scenario, call, say};
use godot::classes::{
    Engine, INode, Input, InputMap, Node, Performance, Time, performance::Monitor,
};
use godot::prelude::*;

const NODES: usize = 500;
const ROUNDS: usize = 4000;
const WARM: usize = 50;

/// Marks when the physics step runs and how much was made by then.
#[derive(GodotClass)]
#[class(base = Node, init)]
struct Mark {
    base: Base<Node>,
    at: u64,
    made: i64,
}

#[godot_api]
impl Mark {
    /// The one method the extension declares, for a manifest to state its signature.
    #[func]
    fn made_count(&self) -> i64 {
        self.made
    }
}

#[godot_api]
impl INode for Mark {
    fn physics_process(&mut self, _delta: f64) {
        self.at = Time::singleton().get_ticks_usec();
        self.made = made();
    }
}

fn made() -> i64 {
    call("HandCount", "made", &[])
        .try_to::<i64>()
        .map_or(0, |held| held)
}

fn count(held: usize) -> i64 {
    i64::try_from(held).map_or(-1, |value| value)
}

/// The row of one side of a case. `spent` stays in the order it was taken: the samples are kept
/// in `raw`, to be said once nothing else is timed.
fn told(name: &str, side: &str, spent: &[u64], allocated: f64, raw: &mut Vec<String>) {
    let mut ordered = spent.to_vec();
    ordered.sort_unstable();
    let at = |percent| rank::rank(ordered.len(), percent).and_then(|at| ordered.get(at));
    let (Some(median), Some(tail)) = (at(50), at(95)) else {
        say(&[text("fault: no samples of "), text(name)]);
        return;
    };
    say(&[
        text("COST\t"),
        text(name),
        text("\tus\t"),
        text(side),
        text("\t"),
        int(count(spent.len())),
        text("\t"),
        int(i64::try_from(*median).map_or(-1, |held| held)),
        text("\t"),
        int(i64::try_from(*tail).map_or(-1, |held| held)),
        text("\t"),
        real(allocated),
    ]);
    let taken: Vec<String> = spent.iter().map(u64::to_string).collect();
    raw.push([name, "\t", side, "\t", &taken.join(" ")].concat());
}

/// Whether two nodes that started at the same place went equally far. The sides tick on alternate
/// frames, so one may be a tick ahead: a hundredth of the way is allowed for that.
fn travelled_alike(generated: &Gd<Node>, hand: &Gd<Node>, start: Vector2) -> bool {
    let travel = |node: &Gd<Node>| {
        node.get("position")
            .try_to::<Vector2>()
            .map(|at| f64::from((at - start).length()))
    };
    match (travel(generated), travel(hand)) {
        (Ok(one), Ok(other)) => (one - other).abs() <= one.max(other) * 0.01,
        _ => false,
    }
}

struct Costs {
    first: Gd<Mark>,
    last: Gd<Mark>,
    kinds: [(&'static str, &'static str, &'static str); 2],
    sides: [Vec<Gd<Node>>; 2],
    kind: usize,
    step: usize,
    times: [Vec<u64>; 2],
    blocks: [i64; 2],
    after: Option<Plan>,
    /// The samples of every case, said after the last one.
    raw: Vec<String>,
}

pub(super) fn costs(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    Engine::singleton().set_physics_ticks_per_second(400);
    for action in ["left", "right", "up", "down"] {
        InputMap::singleton().add_action(action);
    }
    Input::singleton().action_press("right");
    say(&[text(
        "COST\tcase\tunit\tside\tsamples\tp50\tp95\tallocations",
    )]);
    let (Some(worker), Some(hand)) = (new_node("Worker"), new_node("HandWorker")) else {
        say(&[text("MISSING Worker or HandWorker")]);
        return Box::new(crate::Done);
    };
    let pair = [worker, hand];
    let mut raw = Vec::new();
    for (of, turns) in [("mix", 400_000_i64), ("walk", 20_000), ("label", 20_000)] {
        let mut spent: [Vec<u64>; 2] = [Vec::new(), Vec::new()];
        let mut allocated = [0_i64; 2];
        let mut gave: [Variant; 2] = [Variant::nil(), Variant::nil()];
        for round in 0..120_usize {
            for turn in 0..2_usize {
                let side = if round % 2 == 0 { turn } else { 1 - turn };
                let Some(body) = pair.get(side) else {
                    continue;
                };
                put(body, "position", Vector2::ZERO.to_variant());
                let before = made();
                let start = Time::singleton().get_ticks_usec();
                let answer = ask(body, of, &[int(turns)]);
                let took = Time::singleton().get_ticks_usec() - start;
                if let Some(held) = gave.get_mut(side) {
                    *held = answer;
                }
                if round >= 20 {
                    if let Some(list) = spent.get_mut(side) {
                        list.push(took);
                    }
                    if let Some(total) = allocated.get_mut(side) {
                        *total += made() - before;
                    }
                }
            }
            if gave[0] != gave[1] {
                say(&[
                    text("fault: not the same "),
                    gave.iter().cloned().collect::<VarArray>().to_variant(),
                ]);
            }
        }
        for (side, label) in ["generated", "hand"].iter().enumerate() {
            let name = [of, " ", &turns.to_string(), " turns"].concat();
            #[expect(clippy::cast_precision_loss, reason = "a count of blocks")]
            let allocations = allocated.get(side).map_or(0.0, |held| *held as f64 / 100.0);
            if let Some(list) = spent.get(side) {
                told(&name, label, list, allocations, &mut raw);
            }
        }
    }
    for worker in pair {
        worker.free();
    }
    let (mut first, mut last) = (Mark::new_alloc(), Mark::new_alloc());
    first.set_physics_process_priority(-100);
    last.set_physics_process_priority(100);
    host.add_child(&first);
    host.add_child(&last);
    let mut state = Costs {
        first,
        last,
        kinds: [
            ("hero tick", "Hero", "HandHero"),
            ("projectile tick", "Bullet", "HandBullet"),
        ],
        sides: [Vec::new(), Vec::new()],
        kind: 0,
        step: 0,
        times: [Vec::new(), Vec::new()],
        blocks: [0, 0],
        after: None,
        raw,
    };
    state.begin(host);
    Box::new(state)
}

impl Costs {
    fn begin(&mut self, host: &mut Gd<Node>) {
        self.step = 0;
        self.times = [Vec::new(), Vec::new()];
        self.blocks = [0, 0];
        self.sides = [Vec::new(), Vec::new()];
        let Some((_, generated, hand)) = self.kinds.get(self.kind).copied() else {
            return;
        };
        for (side, class) in [generated, hand].iter().enumerate() {
            for at in 0..NODES {
                let Some(node) = new_node(class) else {
                    continue;
                };
                #[expect(clippy::cast_precision_loss, reason = "a row of nodes")]
                put(&node, "position", v2(0.0, at as f64 * 10.0).to_variant());
                ask(&node, "set_physics_process", &[(side == 0).to_variant()]);
                host.add_child(&node);
                if let Some(list) = self.sides.get_mut(side) {
                    list.push(node);
                }
            }
        }
    }

    /// What is left after scenes are made and freed, then the raw samples.
    fn leftovers(raw: Vec<String>) -> Plan {
        let mut plan = Plan::new();
        say(&[text(
            "RETAINED\tcycles\tblocks_held\tobjects\tmemory_static_bytes",
        )]);
        for block in 0..5_i64 {
            plan = plan
                .run(|host| {
                    for _ in 0..200 {
                        let mut all: Vec<Gd<Node>> = Vec::new();
                        for _ in 0..20 {
                            if let Some(hero) = new_node("Hero") {
                                host.add_child(&hero);
                                all.push(hero);
                            }
                            if let Some(worker) = new_node("Worker") {
                                ask(&worker, "mix", &[int(100)]);
                                all.push(worker);
                            }
                        }
                        for node in all {
                            node.free();
                        }
                    }
                })
                .frames(1)
                .run(move |_| {
                    let monitor = |which| real(Performance::singleton().get_monitor(which));
                    say(&[
                        text("RETAINED\t"),
                        int((block + 1) * 200),
                        text("\t"),
                        call("HandCount", "held", &[]),
                        text("\t"),
                        monitor(Monitor::OBJECT_COUNT),
                        text("\t"),
                        monitor(Monitor::MEMORY_STATIC),
                    ]);
                });
        }
        plan.run(move |_| {
            for series in &raw {
                say(&[text("SAMPLES\t"), text(series)]);
            }
            say(&[text("END")]);
        })
        .over()
    }
}

impl Scenario for Costs {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        false
    }

    fn physics(&mut self, host: &mut Gd<Node>, delta: f64) -> bool {
        if let Some(plan) = self.after.as_mut() {
            return plan.step(host, delta);
        }
        self.step += 1;
        let side = (self.step - 1) % 2;
        if self.step > WARM {
            // What ran is what the step before this one let run.
            let (first, last) = (self.first.bind().at, self.last.bind().at);
            if let Some(list) = self.times.get_mut(1 - side) {
                list.push(last.saturating_sub(first));
            }
            let blocks = self.last.bind().made - self.first.bind().made;
            if let Some(total) = self.blocks.get_mut(1 - side) {
                *total += blocks;
            }
        }
        for (of, list) in self.sides.iter().enumerate() {
            for node in list {
                ask(node, "set_physics_process", &[(of == side).to_variant()]);
            }
        }
        if self.step < WARM + ROUNDS {
            return false;
        }
        let Some((name, _, _)) = self.kinds.get(self.kind).copied() else {
            return true;
        };
        for of in 0..2 {
            let label = if of == 0 { "generated" } else { "hand" };
            #[expect(clippy::cast_precision_loss, reason = "counts of blocks and samples")]
            let per = {
                let samples = self.times.get(of).map_or(1, Vec::len).max(1) as f64;
                self.blocks.get(of).map_or(0.0, |held| *held as f64) / samples / NODES as f64
            };
            if let Some(list) = self.times.get(of) {
                told(&[name, " of 500"].concat(), label, list, per, &mut self.raw);
            }
        }
        let [generated, hand] = &self.sides;
        for (at, (one, other)) in generated.iter().zip(hand).enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a row of nodes")]
            let start = v2(0.0, at as f64 * 10.0);
            if !travelled_alike(one, other, start) {
                say(&[
                    text("fault: the sides did not travel alike in "),
                    text(name),
                ]);
                break;
            }
        }
        for node in self.sides.iter().flatten() {
            node.clone().free();
        }
        self.kind += 1;
        if self.kind < self.kinds.len() {
            self.begin(host);
            return false;
        }
        let mut plan = Self::leftovers(std::mem::take(&mut self.raw));
        plan.start(host);
        self.after = Some(plan);
        false
    }
}
