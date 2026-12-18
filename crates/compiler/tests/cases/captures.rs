//! A value saved before two waits and read only after the second.

use crate::support::{Fixture, Outcome, port};
use visual::authoring::Refactor;
use visual::graph::{DataType, Kind, Literal, Pin};

/// `keep` announces `go`; the handler saves `value` in a variable, waits
/// twice and only then puts the variable in `kept`. `change` writes `value`.
pub(crate) fn add_to(fixture: &mut Fixture) -> Outcome {
    let int = DataType::Integer;
    let class = fixture.class("Keeper")?;
    let value = fixture.member(class, "value", int, Literal::Integer(37))?;
    let kept = fixture.member(class, "kept", int, Literal::Integer(-1))?;
    let go = fixture.declare(&Refactor::CreateSignal { owner: Some(class) })?;
    fixture.commit(&Refactor::Rename {
        id: go,
        name: "go".into(),
    })?;

    let mut keep = fixture.method(class, "keep", vec![], vec![])?;
    let ret = fixture.returns(&mut keep)?;
    let emit = fixture.place_in(keep.graph, Kind::Emit(go))?;
    fixture.connect_in(keep.graph, (keep.entry, Pin::Next), (emit, Pin::Enter))?;
    fixture.connect_in(keep.graph, (emit, Pin::Next), (ret, Pin::Enter))?;

    let holding = fixture.method(class, "holding", vec![], vec![])?;
    let graph = holding.graph;
    let held = fixture.variable(holding.id, "held", int)?;
    let handler = fixture.place_in(graph, Kind::Handler(go))?;
    let get = fixture.place_in(graph, Kind::Get(value))?;
    let save = fixture.place_in(graph, Kind::Set(held))?;
    let first = fixture.place_in(graph, Kind::Delay)?;
    let second = fixture.place_in(graph, Kind::Delay)?;
    let read = fixture.place_in(graph, Kind::Get(held))?;
    let put = fixture.place_in(graph, Kind::Set(kept))?;
    fixture.connect_in(graph, (get, Pin::Value), (save, Pin::Value))?;
    fixture.connect_in(graph, (handler, Pin::Next), (save, Pin::Enter))?;
    fixture.connect_in(graph, (save, Pin::Next), (first, Pin::Enter))?;
    fixture.connect_in(graph, (first, Pin::Completed), (second, Pin::Enter))?;
    fixture.connect_in(graph, (second, Pin::Completed), (put, Pin::Enter))?;
    fixture.connect_in(graph, (read, Pin::Value), (put, Pin::Value))?;

    let mut change = fixture.method(class, "change", vec![], vec![])?;
    let ret = fixture.returns(&mut change)?;
    let hundred = fixture.literal_in(change.graph, Literal::Integer(100))?;
    let write = fixture.place_in(change.graph, Kind::Set(value))?;
    fixture.connect_in(change.graph, (hundred, Pin::Value), (write, Pin::Value))?;
    fixture.connect_in(change.graph, (change.entry, Pin::Next), (write, Pin::Enter))?;
    fixture.connect_in(change.graph, (write, Pin::Next), (ret, Pin::Enter))?;

    for (name, member) in [("kept_value", kept), ("value_now", value)] {
        let out = port("out", Literal::Integer(0));
        let mut report = fixture.method(class, name, vec![], vec![out])?;
        let ret = fixture.returns(&mut report)?;
        let pin = fixture.port_of(report.id, false, 0)?;
        let get = fixture.place_in(report.graph, Kind::Get(member))?;
        fixture.connect_in(report.graph, (get, Pin::Value), (ret, pin))?;
        fixture.connect_in(report.graph, (report.entry, Pin::Next), (ret, Pin::Enter))?;
    }
    Ok(())
}
