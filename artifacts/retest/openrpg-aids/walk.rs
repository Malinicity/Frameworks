//! Sandbox only: the documents of the walkthrough cases.

use super::Made;
use crate::support::{Fixture as Builder, port};
use visual::authoring::{Refactor, TunnelDraft};
use visual::document::encode;
use visual::graph::{DataType, Float, Kind, Literal, NodeId, Pin};
use visual::semantic::Carries;

fn say(builder: &mut Builder, graph: visual::document::GraphId, text: &str) -> Made<NodeId> {
    let print = builder.place_in(graph, Kind::Print)?;
    let held = builder.literal_in(graph, Literal::Text(text.into()))?;
    builder.connect_in(graph, (held, Pin::Value), (print, Pin::Message))?;
    Ok(print)
}

/// `pick` branches, `route` switches.
fn choices(builder: &mut Builder) -> Made<()> {
    let flag = || vec![port("flag", Literal::Boolean(false))];
    let pick = builder.function("pick", flag(), vec![])?;
    let given = builder.port_of(pick.id, true, 0)?;
    let branch = builder.place_in(pick.graph, Kind::Branch)?;
    let yes = say(builder, pick.graph, "TAKEN_TRUE")?;
    let no = say(builder, pick.graph, "TAKEN_FALSE")?;
    builder.connect_in(pick.graph, (pick.entry, given), (branch, Pin::Condition))?;
    builder.connect_in(pick.graph, (pick.entry, Pin::Next), (branch, Pin::Enter))?;
    builder.connect_in(pick.graph, (branch, Pin::True), (yes, Pin::Enter))?;
    builder.connect_in(pick.graph, (branch, Pin::False), (no, Pin::Enter))?;

    let (side, cases) = builder.enumeration("Side", &["Left", "Right"])?;
    let [left, right] = cases.as_slice() else {
        return Err("two cases".into());
    };
    let route = builder.function("route", flag(), vec![])?;
    let given = builder.port_of(route.id, true, 0)?;
    let held = builder.variable(route.id, "current", DataType::Enum(side))?;
    let graph = route.graph;
    let branch = builder.place_in(graph, Kind::Branch)?;
    let one = builder.literal_in(graph, Literal::Case { of: side, case: *left })?;
    let other = builder.literal_in(graph, Literal::Case { of: side, case: *right })?;
    let to_left = builder.place_in(graph, Kind::Set(held))?;
    let to_right = builder.place_in(graph, Kind::Set(held))?;
    let read = builder.place_in(graph, Kind::Get(held))?;
    let switch = builder.place_in(graph, Kind::Switch(side))?;
    let first = say(builder, graph, "WENT_LEFT")?;
    let second = say(builder, graph, "WENT_RIGHT")?;
    builder.connect_in(graph, (route.entry, given), (branch, Pin::Condition))?;
    builder.connect_in(graph, (route.entry, Pin::Next), (branch, Pin::Enter))?;
    builder.connect_in(graph, (branch, Pin::True), (to_left, Pin::Enter))?;
    builder.connect_in(graph, (branch, Pin::False), (to_right, Pin::Enter))?;
    builder.connect_in(graph, (one, Pin::Value), (to_left, Pin::Value))?;
    builder.connect_in(graph, (other, Pin::Value), (to_right, Pin::Value))?;
    builder.connect_in(graph, (to_left, Pin::Next), (switch, Pin::Enter))?;
    builder.connect_in(graph, (to_right, Pin::Next), (switch, Pin::Enter))?;
    builder.connect_in(graph, (read, Pin::Value), (switch, Pin::Value))?;
    builder.connect_in(graph, (switch, Pin::Port(*left)), (first, Pin::Enter))?;
    builder.connect_in(graph, (switch, Pin::Port(*right)), (second, Pin::Enter))?;
    Ok(())
}

/// A class whose method expands one macro twice. One that reads its instance
/// first prints a member of it, which is what lets a breakpoint be filtered.
fn walker(builder: &mut Builder, reads_self: bool) -> Made<()> {
    let made = builder.commit(&Refactor::CreateMacro)?;
    let (id, inside) = made.symbol.zip(made.graph).ok_or("no macro")?;
    builder
        .authoring
        .rename_graph(inside, "shout")
        .map_err(|error| error.message())?;
    let exec = |name: &str| TunnelDraft {
        id: None,
        name: name.into(),
        carries: Carries::Execution,
    };
    builder.commit(&Refactor::SetTunnels {
        id,
        inputs: vec![exec("in")],
        outputs: vec![exec("out")],
    })?;
    let declared = builder.authoring.symbols().expansion(id).ok_or("no macro")?;
    let enter = Pin::Port(declared.inputs.first().ok_or("no input")?.id);
    let leave = Pin::Port(declared.outputs.first().ok_or("no output")?.id);
    let session = builder.authoring.session(inside).ok_or("no body")?;
    let find = |kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    let inputs = find(Kind::Inputs(id)).ok_or("no inputs node")?;
    let outputs = find(Kind::Outputs(id)).ok_or("no outputs node")?;
    let shout = say(builder, inside, "SHOUT")?;
    builder.connect_in(inside, (inputs, enter), (shout, Pin::Enter))?;
    builder.connect_in(inside, (shout, Pin::Next), (outputs, leave))?;

    let class = builder.class("Walker")?;
    let step = builder.method(class, "step", vec![], vec![])?;
    let first = builder.place_in(step.graph, Kind::Expand(id))?;
    let second = builder.place_in(step.graph, Kind::Expand(id))?;
    let mut before = (step.entry, Pin::Next);
    if reads_self {
        let mood = Literal::Text("CALM".into());
        let mood = builder.member(class, "mood", DataType::Text, mood)?;
        let get = builder.place_in(step.graph, Kind::Get(mood))?;
        let print = builder.place_in(step.graph, Kind::Print)?;
        builder.connect_in(step.graph, (get, Pin::Value), (print, Pin::Message))?;
        builder.connect_in(step.graph, before, (print, Pin::Enter))?;
        before = (print, Pin::Next);
    }
    builder.connect_in(step.graph, before, (first, enter))?;
    builder.connect_in(step.graph, (first, leave), (second, enter))?;
    Ok(())
}

#[test]
#[ignore = "writes documents on request"]
fn the_walkthrough_documents_are_written() -> Made<()> {
    let _ = Float::new(0.0);
    let to = std::path::PathBuf::from(std::env::var_os("SANDBOX_DIR").ok_or("no SANDBOX_DIR")?);
    let write = |name: &str, builder: &Builder| -> Made<()> {
        let data = builder.authoring.snapshot().map_err(|_| "not saved")?;
        let text = encode(&data).map_err(|_| "not encoded")?;
        std::fs::write(to.join(name), text)?;
        Ok(())
    };

    let mut walk = Builder::new(0x3A1)?;
    choices(&mut walk)?;
    walker(&mut walk, false)?;
    write("walk.fwdoc", &walk)?;

    let mut crowd = Builder::new(0x3D4)?;
    walker(&mut crowd, true)?;
    write("crowd.fwdoc", &crowd)?;

    let mut provider = Builder::new(0x3B2)?;
    let class = provider.class("Stats")?;
    let answer = vec![port("value", Literal::Boolean(false))];
    let mut armed = provider.method(class, "armed", vec![], answer)?;
    let ret = provider.returns(&mut armed)?;
    let value = provider.port_of(armed.id, false, 0)?;
    let held = provider.literal_in(armed.graph, Literal::Boolean(true))?;
    provider.connect_in(armed.graph, (held, Pin::Value), (ret, value))?;
    provider.connect_in(armed.graph, (armed.entry, Pin::Next), (ret, Pin::Enter))?;
    write("provider.fwdoc", &provider)?;

    let mut consumer = Builder::new(0x3C3)?;
    let probe = consumer.function("probe", vec![], vec![])?;
    let print = say(&mut consumer, probe.graph, "CONSUMER")?;
    consumer.connect_in(probe.graph, (probe.entry, Pin::Next), (print, Pin::Enter))?;
    consumer.commit(&Refactor::Import {
        document: provider.authoring.id(),
        symbol: class,
        name: "Stats".into(),
    })?;
    write("consumer.fwdoc", &consumer)
}
