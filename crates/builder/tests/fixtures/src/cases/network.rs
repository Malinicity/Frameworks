//! The main scene of a game of two: one machine hosts, the other joins.

use crate::ops::{ask, get, int, new_node, put, text};
use crate::plan::Plan;
use crate::{Scenario, say};
use godot::classes::{INode, Node, Os};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(base = Node, init)]
struct MatchMain {
    base: Base<Node>,
    scenario: Option<Box<dyn Scenario>>,
}

fn who(held: &Gd<Node>) -> Variant {
    ask(held, "who", &[])
}

fn score_is(held: &Gd<Node>, want: i64) -> impl FnMut(&mut Gd<Node>) -> bool + 'static + use<> {
    let held = held.clone();
    move |_| get(&held, "score") == int(want)
}

fn field_is(
    held: &Gd<Node>,
    name: &'static str,
    want: i64,
) -> impl FnMut(&mut Gd<Node>) -> bool + 'static + use<> {
    let held = held.clone();
    move |_| get(&held, name) == int(want)
}

#[godot_api]
impl INode for MatchMain {
    fn ready(&mut self) {
        let arguments = Os::singleton().get_cmdline_user_args();
        let (Some(role), Some(port)) = (arguments.get(0), arguments.get(1)) else {
            say(&[text("NO ARGUMENTS")]);
            self.base().get_tree().quit();
            return;
        };
        let port: i64 = port.to_string().parse().map_or(0, |held| held);
        let mut host = self.base().clone();
        let Some(mut matched) = new_node("Match") else {
            say(&[text("MISSING Match")]);
            self.base().get_tree().quit();
            return;
        };
        matched.set_name("Match");
        host.add_child(&matched);
        ask(&matched, "watch", &[]);
        let board = host.get_node_as::<Node>("Board");
        say(&[text("CONFIG "), ask(&matched, "get_node_rpc_config", &[])]);
        let plan = if role == "host" {
            hosting(&matched, &board, port)
        } else {
            joining(&matched, &board, port)
        };
        self.scenario = Some(plan.begin(&mut host));
    }

    fn process(&mut self, delta: f64) {
        let mut host = self.base().clone();
        let Some(scenario) = self.scenario.as_mut() else {
            return;
        };
        if scenario.step(&mut host, delta) {
            host.get_tree().quit();
        }
    }
}

fn hosting(matched: &Gd<Node>, board: &Gd<Node>, port: i64) -> Plan {
    put(matched, "score", int(7));
    let opened = ask(matched, "open", &[int(port)]);
    say(&[
        text("OPEN "),
        opened.clone(),
        text(" "),
        who(matched),
        text(" "),
        ask(matched, "decides", &[]),
    ]);
    if opened != true.to_variant() {
        return Plan::new()
            .run(|host| host.get_tree().quit_ex().exit_code(1).done())
            .over();
    }
    say(&[text("HOST_READY")]);
    say(&[text("TWICE "), ask(matched, "open", &[int(70000)])]);
    say(&[text("OPEN "), ask(matched, "open", &[int(port)])]);
    let (m, b) = (matched.clone(), board.clone());
    Plan::new()
        .until_within(20.0, score_is(matched, 11))
        .run({
            let m = m.clone();
            move |_| say(&[text("SCORE "), get(&m, "score")])
        })
        .run({
            let m = m.clone();
            move |host| {
                put(&b, "points", int(5));
                let first = host
                    .get_multiplayer()
                    .and_then(|api| api.get_peers().as_slice().first().copied())
                    .map_or_else(Variant::nil, |peer| int(i64::from(peer)));
                ask(&m, "hand_over", &[first]);
            }
        })
        .until_within(20.0, score_is(matched, 20))
        .run({
            let m = m.clone();
            move |_| {
                say(&[
                    text("SCORE "),
                    get(&m, "score"),
                    text(" "),
                    ask(&m, "decides", &[]),
                ])
            }
        })
        .until_within(20.0, field_is(matched, "left", 1))
        .run({
            let m = m.clone();
            move |_| say(&[text("ALONE "), ask(&m, "decides", &[])])
        })
        .until_within(20.0, field_is(matched, "came", 2))
        .until_within(20.0, field_is(matched, "left", 2))
        .run(move |_| say(&[text("END "), get(&m, "score")]))
        .over()
}

fn joining(matched: &Gd<Node>, board: &Gd<Node>, port: i64) -> Plan {
    let ws = text("ws://127.0.0.1:1");
    say(&[text("NOWHERE "), ask(matched, "enter_web", &[ws])]);
    let (m, b) = (matched.clone(), board.clone());
    Plan::new()
        .until_within(20.0, field_is(matched, "failed", 1))
        .run({
            let m = m.clone();
            move |_| {
                say(&[text("FAILED "), get(&m, "failed")]);
                say(&[text("ENTER "), ask(&m, "enter", &[int(port)])]);
            }
        })
        .until_within(20.0, score_is(matched, 7))
        .run({
            let m = m.clone();
            move |_| {
                let mine = who(&m).try_to::<i64>().is_ok_and(|held| held > 1);
                say(&[
                    text("SCORE "),
                    get(&m, "score"),
                    text(" "),
                    ask(&m, "decides", &[]),
                    text(" "),
                    mine.to_variant(),
                ]);
                // Without authority nothing is sent, and the host refuses who insists.
                say(&[
                    text("CLAIM "),
                    ask(&m, "claim", &[int(99)]),
                    text(" "),
                    get(&m, "score"),
                ]);
                let mut node = m.clone();
                node.rpc_id(1, "set_score", &[int(99)]);
                // The check says no, a text is no number, and nobody is there.
                say(&[text("ASK "), ask(&m, "ask_for", &[int(-3)])]);
                node.rpc_id(1, "ask", &[text("many")]);
                if let Some(mut spare) = new_node("Match") {
                    spare.set_name("Spare");
                    if let Some(mut parent) = m.get_parent() {
                        parent.add_child(&spare);
                    }
                    ask(&spare, "ask_for", &[int(50)]);
                }
                say(&[text("ASK "), ask(&m, "ask_for", &[int(11)])]);
            }
        })
        .until_within(20.0, score_is(matched, 11))
        .run({
            let m = m.clone();
            move |_| say(&[text("SCORE "), get(&m, "score")])
        })
        .until_within(20.0, {
            let b = b.clone();
            move |_| get(&b, "points") == int(5)
        })
        .run({
            let b = b.clone();
            move |_| {
                let heard = get(&b, "heard").try_to::<i64>().is_ok_and(|held| held > 0);
                say(&[
                    text("SHARED "),
                    get(&b, "points"),
                    text(" "),
                    heard.to_variant(),
                ]);
            }
        })
        .until_within(20.0, {
            let m = m.clone();
            move |_| ask(&m, "decides", &[]) == true.to_variant()
        })
        .run({
            let m = m.clone();
            move |_| {
                say(&[
                    text("CLAIM "),
                    ask(&m, "claim", &[int(20)]),
                    text(" "),
                    get(&m, "score"),
                ])
            }
        })
        .seconds(0.5)
        .run({
            let m = m.clone();
            move |_| {
                ask(&m, "quit_game", &[]);
                say(&[
                    text("OUT "),
                    who(&m),
                    text(" "),
                    ask(&m, "decides", &[]),
                    text(" "),
                    ask(&m, "claim", &[int(5)]),
                    text(" "),
                    get(&m, "score"),
                ]);
                say(&[text("ENTER "), ask(&m, "enter", &[int(port)])]);
            }
        })
        .until_within(20.0, score_is(matched, 20))
        .run({
            let m = m.clone();
            move |_| {
                say(&[
                    text("SCORE "),
                    get(&m, "score"),
                    text(" "),
                    ask(&m, "decides", &[]),
                ])
            }
        })
        .seconds(0.3)
        .run(move |_| {
            ask(&m, "quit_game", &[]);
        })
        .over()
}
