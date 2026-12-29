//! A program whose waits are inside macros, one of them nested, for the map of
//! continuations and for the debugger that steps over them.

use super::support::*;
use compiler::{Generated, Input, compile};
use visual::authoring::{Refactor, TunnelDraft};
use visual::document::GraphId;
use visual::graph::{Kind, Literal, NodeId, Pin, SymbolId};
use visual::semantic::Carries;

/// A macro of one way in and one way out, with the pins of its body's ends.
struct Napping {
    id: SymbolId,
    graph: GraphId,
    enter: (NodeId, Pin),
    leave: (NodeId, Pin),
    /// The pins of a use of it.
    pins: (Pin, Pin),
}

fn napping(fixture: &mut Fixture) -> Made<Napping> {
    let made = fixture.commit(&Refactor::CreateMacro)?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no macro")?;
    let tunnel = |name: &str| TunnelDraft {
        id: None,
        name: name.into(),
        carries: Carries::Execution,
    };
    fixture.commit(&Refactor::SetTunnels {
        id,
        inputs: vec![tunnel("enter")],
        outputs: vec![tunnel("leave")],
    })?;
    let declared = fixture.authoring.symbols().expansion(id);
    let declared = declared.ok_or("no declaration")?;
    let enter = Pin::Port(declared.inputs.first().ok_or("no input")?.id);
    let leave = Pin::Port(declared.outputs.first().ok_or("no output")?.id);
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    let inputs = find(Kind::Inputs(id)).ok_or("no inputs node")?;
    let outputs = find(Kind::Outputs(id)).ok_or("no outputs node")?;
    Ok(Napping {
        id,
        graph,
        enter: (inputs, enter),
        leave: (outputs, leave),
        pins: (enter, leave),
    })
}

fn print(fixture: &mut Fixture, graph: GraphId, text: &str) -> Made<NodeId> {
    let text = fixture.literal_in(graph, Literal::Text(text.into()))?;
    let print = fixture.place_in(graph, Kind::Print)?;
    fixture.connect_in(graph, (text, Pin::Value), (print, Pin::Message))?;
    Ok(print)
}

/// An `Actor` whose `pulse` starts a handler that goes twice through a macro
/// of two waits: one that is all of a macro of its own, and one before a
/// print. It prints `rested`, `woke` and, once both uses ran, `up`.
pub fn program() -> Made<Generated> {
    let mut fixture = Fixture::new(21)?;
    let nap = napping(&mut fixture)?;
    let delay = fixture.place_in(nap.graph, Kind::Delay)?;
    fixture.connect_in(nap.graph, nap.enter, (delay, Pin::Enter))?;
    fixture.connect_in(nap.graph, (delay, Pin::Completed), nap.leave)?;

    let rest = napping(&mut fixture)?;
    let first = fixture.place_in(rest.graph, Kind::Expand(nap.id))?;
    let woke = print(&mut fixture, rest.graph, "woke")?;
    let delay = fixture.place_in(rest.graph, Kind::Delay)?;
    let rested = print(&mut fixture, rest.graph, "rested")?;
    fixture.connect_in(rest.graph, rest.enter, (first, nap.pins.0))?;
    fixture.connect_in(rest.graph, (first, nap.pins.1), (woke, Pin::Enter))?;
    fixture.connect_in(rest.graph, (woke, Pin::Next), (delay, Pin::Enter))?;
    fixture.connect_in(rest.graph, (delay, Pin::Completed), (rested, Pin::Enter))?;
    fixture.connect_in(rest.graph, (rested, Pin::Next), rest.leave)?;

    let actor = fixture.class("Actor")?;
    let go = fixture.signal(actor, "go", vec![])?;
    let pulse = fixture.method(actor, "pulse", vec![], vec![])?;
    let emit = fixture.place_in(pulse.graph, Kind::Emit(go))?;
    fixture.connect_in(pulse.graph, (pulse.entry, Pin::Next), (emit, Pin::Enter))?;
    let sleep = fixture.method(actor, "sleep", vec![], vec![])?;
    let graph = sleep.graph;
    let handler = fixture.place_in(graph, Kind::Handler(go))?;
    let one = fixture.place_in(graph, Kind::Expand(rest.id))?;
    let two = fixture.place_in(graph, Kind::Expand(rest.id))?;
    let up = print(&mut fixture, graph, "up")?;
    fixture.connect_in(graph, (handler, Pin::Next), (one, rest.pins.0))?;
    fixture.connect_in(graph, (one, rest.pins.1), (two, rest.pins.0))?;
    fixture.connect_in(graph, (two, rest.pins.1), (up, Pin::Enter))?;
    Ok(compile(&Input::capture(&fixture.authoring, |_| None)?)?)
}

#[test]
fn an_emission_asks_for_a_receiver_before_it_builds_anything() -> Outcome {
    let generated = program()?;
    let mut files = generated.files.iter();
    let functions = files.find(|file| file.path == "src/functions.rs");
    let text = &functions.ok_or("no functions.rs")?.text;
    let asks = text.find("if object.has_connections(&support::name(\"go\")) {");
    let sends = text.find("object.emit_signal(&support::name(\"go\")");
    assert!(asks.is_some() && asks < sends, "{text}");
    // Blocked signals are refused with nobody connected too.
    let blocked = text.find("} else if object.is_blocking_signals() {");
    assert!(sends < blocked, "{text}");
    Ok(())
}
