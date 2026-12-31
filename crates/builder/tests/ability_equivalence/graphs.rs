//! The abilities of canon 16.3 written as graphs, and the tables of the rules
//! they name. The handwritten half declares the same ones in Rust.

use crate::slash::{self, Body, Value};
use crate::support::{Fixture, Made, Outcome};
use crate::tables::{add, seconds, text};
use visual::authoring::Authoring;
use visual::graph::{
    AbilityEvent, AbilityNode, Builtin, DataType, Float, Kind, Literal, NodeId, Parts, Pin,
    Relation, ValueType,
};

/// Every ability, each a class of its own name.
const ALL: [fn(&mut Body<'_>) -> Outcome; 11] = [
    strike, heal, rouse, sweep, charge, aura, welcome, pulse, sentry, rally, decree,
];
const NAMES: [&str; 11] = [
    "Strike", "Heal", "Rouse", "Sweep", "Charge", "Aura", "Welcome", "Pulse", "Sentry", "Rally",
    "Decree",
];

fn yes(value: bool) -> Literal {
    Literal::Boolean(value)
}

/// The pins of `node` that carry data, in their order.
fn data(body: &Body<'_>, node: NodeId, gives: bool) -> Made<Vec<Value>> {
    let session = body
        .fixture
        .authoring
        .session(body.graph)
        .ok_or("no body")?;
    let held = session.graph().node(node).ok_or("no node")?;
    let pins = if gives { held.outputs() } else { held.inputs() };
    let data = pins
        .iter()
        .filter(|spec| matches!(spec.ty, ValueType::Data(_)));
    Ok(data.map(|spec| (node, spec.pin)).collect())
}

/// Enter `node` from `from` and say where it goes on.
fn after(body: &mut Body<'_>, from: Value, node: NodeId) -> Made<Value> {
    body.wire(from, (node, Pin::Enter))?;
    let session = body
        .fixture
        .authoring
        .session(body.graph)
        .ok_or("no body")?;
    let held = session.graph().node(node).ok_or("no node")?;
    let waits = held.outputs().iter().any(|spec| spec.pin == Pin::Completed);
    let out = if waits { Pin::Completed } else { Pin::Next };
    Ok((node, out))
}

fn step(body: &mut Body<'_>, from: Value, node: AbilityNode, values: &[Literal]) -> Made<Value> {
    let node = body.with(node, values)?;
    after(body, from, node)
}

fn start(body: &mut Body<'_>) -> Made<Value> {
    let activated = body.node(AbilityNode::On(AbilityEvent::Activated))?;
    Ok((activated, Pin::Next))
}

fn commit(body: &mut Body<'_>, from: Value) -> Made<Value> {
    step(body, from, AbilityNode::Commit, &[])
}

fn apply(body: &mut Body<'_>, from: Value, effect: &str, target: bool) -> Made<Value> {
    step(body, from, AbilityNode::Apply, &[text(effect), yes(target)])
}

/// A branch from `from` on `condition`: the node, whose ways are True and False.
fn branch(body: &mut Body<'_>, from: Value, condition: Value) -> Made<NodeId> {
    let branch = body.fixture.place_in(body.graph, Kind::Branch)?;
    body.wire(condition, (branch, Pin::Condition))?;
    body.wire(from, (branch, Pin::Enter))?;
    Ok(branch)
}

fn strike(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let immune = body.with(AbilityNode::HasTag, &[text("State.Immune"), yes(true)])?;
    let checked = branch(body, from, (immune, Pin::Slot(0)))?;
    step(body, (checked, Pin::True), AbilityNode::End, &[yes(true)])?;
    let at = commit(body, (checked, Pin::False))?;
    let at = apply(body, at, "Hurt", true)?;
    // Where it happens, how much, and that its owner caused it.
    let spot = |parts: [f64; 3]| {
        let parts = parts.into_iter().filter_map(Float::new).collect();
        Literal::Builtin(Builtin::Vector3, Parts::Reals(parts))
    };
    let (at_spot, up) = (spot([1.0, 2.0, 3.0]), spot([0.0, 1.0, 0.0]));
    let told = [
        text("Cue.Hit"),
        yes(true),
        at_spot,
        up,
        seconds(4.0),
        yes(false),
    ];
    step(body, at, AbilityNode::Cue, &told)?;
    Ok(())
}

fn heal(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let at = commit(body, from)?;
    let at = apply(body, at, "Mend", false)?;
    step(body, at, AbilityNode::Cue, &[text("Cue.Hit"), yes(false)])?;
    Ok(())
}

fn rouse(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let at = apply(body, from, "Buff", false)?;
    let at = apply(body, at, "Weaken", true)?;
    let sent = [text("Event.Weakened"), seconds(2.0), yes(true)];
    step(body, at, AbilityNode::Send, &sent)?;
    Ok(())
}

/// Ask the actor for targets one at a time: it answers each request at once
/// with what it found, and with nothing when there is no more.
fn sweep(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let ask = |request: &str| [text("Area.Hit"), yes(false), text(request)];
    let first = body.with(AbilityNode::WaitEvent, &ask("Area.Seek"))?;
    let at = after(body, from, first)?;
    let next = body.with(AbilityNode::WaitEvent, &ask("Area.Next"))?;
    let found = greater(body, (first, Pin::Slot(0)))?;
    let one = branch(body, at, found)?;
    let hurt = apply(body, (one, Pin::True), "Hurt", true)?;
    let at = after(body, hurt, next)?;
    let found = greater(body, (next, Pin::Slot(0)))?;
    let more = branch(body, at, found)?;
    let hurt = apply(body, (more, Pin::True), "Hurt", true)?;
    body.wire(hurt, (next, Pin::Enter))
}

fn greater(body: &mut Body<'_>, magnitude: Value) -> Made<Value> {
    let kind = Kind::Relate(Relation::Greater, DataType::Float);
    let node = body.fixture.place_in(body.graph, kind)?;
    let half = body.literal(seconds(0.5))?;
    for (from, to) in [magnitude, half].into_iter().zip(data(body, node, false)?) {
        body.wire(from, to)?;
    }
    Ok(*data(body, node, true)?.first().ok_or("no answer")?)
}

/// A cue that plays while it charges, removed for the blow and added again.
fn charge(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let at = commit(body, from)?;
    let at = step(body, at, AbilityNode::AddCue, &[text("Cue.Aura")])?;
    let at = delay(body, at, 0.3)?;
    let at = apply(body, at, "Hurt", false)?;
    let at = step(body, at, AbilityNode::RemoveCue, &[text("Cue.Aura")])?;
    let at = delay(body, at, 0.3)?;
    let at = step(body, at, AbilityNode::AddCue, &[text("Cue.Aura")])?;
    apply(body, at, "Mend", false)?;
    Ok(())
}

fn delay(body: &mut Body<'_>, from: Value, duration: f64) -> Made<Value> {
    let delay = body.fixture.place_in(body.graph, Kind::Delay)?;
    let duration = body.literal(seconds(duration))?;
    body.wire(duration, (delay, Pin::Seconds))?;
    body.wire(from, (delay, Pin::Enter))?;
    Ok((delay, Pin::Completed))
}

/// A passive: it regenerates for as long as its owner holds it.
fn aura(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let every = [seconds(0.2), Literal::Integer(0)];
    let repeat = body.with(AbilityNode::Repeat, &every)?;
    body.wire(from, (repeat, Pin::Enter))?;
    apply(body, (repeat, Pin::Body), "Regen", false)?;
    Ok(())
}

fn welcome(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    apply(body, from, "Mend", false)?;
    Ok(())
}

fn pulse(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let at = commit(body, from)?;
    apply(body, at, "Daze", false)?;
    Ok(())
}

/// Every wait the other abilities leave out, ending with an answer of no.
fn sentry(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let at = step(body, from, AbilityNode::TagAdded, &[text("State.Marked")])?;
    let at = apply(body, at, "Regen", false)?;
    let at = step(body, at, AbilityNode::EffectApplied, &[text("")])?;
    let at = apply(body, at, "Regen", false)?;
    let at = step(body, at, AbilityNode::EffectRemoved, &[text("")])?;
    let at = apply(body, at, "Regen", false)?;
    let at = step(body, at, AbilityNode::WaitPress, &[])?;
    let at = apply(body, at, "Regen", false)?;
    let at = step(body, at, AbilityNode::WaitRelease, &[])?;
    let at = apply(body, at, "Regen", false)?;
    let confirm = body.node(AbilityNode::WaitConfirm)?;
    let at = after(body, at, confirm)?;
    let answered = branch(body, at, (confirm, Pin::Slot(0)))?;
    apply(body, (answered, Pin::True), "Hurt", false)?;
    apply(body, (answered, Pin::False), "Mend", false)?;
    Ok(())
}

fn rally(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    let at = commit(body, from)?;
    let at = apply(body, at, "Hurt", false)?;
    let at = delay(body, at, 0.2)?;
    apply(body, at, "Mend", false)?;
    Ok(())
}

fn decree(body: &mut Body<'_>) -> Outcome {
    let from = start(body)?;
    apply(body, from, "Hurt", false)?;
    Ok(())
}

/// A document with the graphs, and the same with the tables of their rules.
pub fn game() -> Made<Authoring> {
    let mut fixture = Fixture::new(0xEC1)?;
    for (name, write) in NAMES.iter().zip(ALL) {
        let (_, function) = slash::class(&mut fixture, name)?;
        let mut body = Body {
            fixture: &mut fixture,
            graph: function.graph,
        };
        write(&mut body)?;
    }
    tables(&fixture.authoring)
}

type Row = (&'static str, Vec<(&'static str, Literal)>);

fn effect(name: &'static str, policy: i64, duration: f64, turns: i64, grants: &str) -> Row {
    let fields = vec![
        ("Policy", Literal::Integer(policy)),
        ("Duration", seconds(duration)),
        ("Turns", Literal::Integer(turns)),
        ("Grants", text(grants)),
    ];
    (name, fields)
}

fn change(name: &'static str, effect: &str, attribute: &str, amount: f64) -> Row {
    let fields = vec![
        ("Effect", text(effect)),
        ("Attribute", text(attribute)),
        ("Amount", seconds(amount)),
    ];
    (name, fields)
}

fn cost(amount: f64) -> [(&'static str, Literal); 2] {
    [("Cost", text("Mana")), ("CostAmount", seconds(amount))]
}

fn abilities() -> Vec<Row> {
    let mut rows: Vec<Row> = NAMES
        .iter()
        .map(|name| (*name, vec![("Graph", text(name))]))
        .collect();
    let more: [(&str, Vec<(&str, Literal)>); 8] = [
        (
            "Strike",
            [
                &cost(10.0)[..],
                &[
                    ("Target", Literal::Integer(1)),
                    ("Cooldown", seconds(1.0)),
                    ("CooldownTag", text("Cooldown.Strike")),
                    ("Triggers", text("Event.Strike")),
                ],
            ]
            .concat(),
        ),
        ("Heal", cost(5.0).to_vec()),
        ("Rouse", vec![("Target", Literal::Integer(1))]),
        ("Charge", cost(1.0).to_vec()),
        ("Aura", vec![("Activation", Literal::Integer(2))]),
        ("Welcome", vec![("Activation", Literal::Integer(1))]),
        (
            "Pulse",
            vec![
                ("CooldownTurns", Literal::Integer(2)),
                ("CooldownTag", text("Cooldown.Pulse")),
            ],
        ),
        ("Rally", vec![("NetExecution", Literal::Integer(1))]),
    ];
    for (name, fields) in more {
        for row in &mut rows {
            if row.0 == name {
                row.1.extend(fields.iter().cloned());
            }
        }
    }
    for row in &mut rows {
        if row.0 == "Decree" {
            row.1.push(("NetExecution", Literal::Integer(3)));
        }
    }
    rows
}

fn tables(authoring: &Authoring) -> Made<Authoring> {
    let mut held = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut held.symbols;
    let zero = || Literal::Integer(0);
    add(
        symbols,
        90_000,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", yes(false))],
        &[
            ("Health", vec![("Base", seconds(100.0))]),
            ("Mana", vec![("Base", seconds(50.0))]),
            ("Power", vec![("Base", seconds(10.0))]),
        ],
    );
    let tags = [
        "Event.Strike",
        "Event.Weakened",
        "Area.Seek",
        "Area.Next",
        "Area.Hit",
        "Cooldown.Strike",
        "Cooldown.Pulse",
        "State.Buffed",
        "State.Weak",
        "State.Dazed",
        "State.Marked",
        "State.Immune",
        "Cue.Hit",
        "Cue.Aura",
    ];
    add(
        symbols,
        90_100,
        "Tag",
        &[("Note", text(""))],
        &tags.map(|tag| (tag, vec![])),
    );
    add(
        symbols,
        90_200,
        "Effect",
        &[
            ("Policy", zero()),
            ("Duration", seconds(0.0)),
            ("Turns", zero()),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        &[
            effect("Hurt", 0, 0.0, 0, ""),
            effect("Mend", 0, 0.0, 0, ""),
            effect("Regen", 0, 0.0, 0, ""),
            effect("Buff", 1, 0.4, 0, "State.Buffed"),
            effect("Weaken", 1, 0.4, 0, "State.Weak"),
            effect("Daze", 3, 0.0, 1, "State.Dazed"),
        ],
    );
    add(
        symbols,
        90_300,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", zero()),
            ("Amount", seconds(0.0)),
        ],
        &[
            change("hurt", "Hurt", "Health", -10.0),
            change("mend", "Mend", "Health", 15.0),
            change("regen", "Regen", "Health", 1.0),
            change("buff", "Buff", "Power", 5.0),
            change("weaken", "Weaken", "Power", -3.0),
        ],
    );
    add(
        symbols,
        90_400,
        "Ability",
        &[
            ("Effect", text("")),
            ("Target", zero()),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTurns", zero()),
            ("CooldownTag", text("")),
            ("Cue", text("")),
            ("Graph", text("")),
            ("Triggers", text("")),
            ("Activation", zero()),
            ("NetExecution", zero()),
        ],
        &abilities(),
    );
    // A table is named apart from the structure of its rows, as the editor names them.
    for content in &mut symbols.contents {
        if content.id.number() >= 90_000 {
            content.name = [&*content.name, "Rows"].concat().into();
        }
    }
    held.next_symbol = 10_000_000;
    Ok(Authoring::restore(&held).map_err(|error| error.message())?)
}
