//! A number below zero in every place a constant is written: the generated
//! crate is built with warnings denied, so each spelling has to be one that
//! rustc takes without a word.
//!
//! It is a document of its own because the corpus is at the number of graphs a
//! document holds.

use super::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Authoring, PortDraft};
use visual::document::GraphId;
use visual::graph::{
    DataType, Edit, Endpoint, Float, GraphError, Kind, Literal, NodeId, Pin, Relation,
};

fn int(name: &str) -> PortDraft {
    port(name, Literal::Integer(0))
}

fn real(value: f64) -> Made<Literal> {
    Ok(Literal::Float(Float::new(value).ok_or("not finite")?))
}

/// Write `value` on the input itself, with nothing connected to it.
fn give(fixture: &mut Fixture, graph: GraphId, at: (NodeId, Pin), value: Literal) -> Outcome {
    let (node, pin) = at;
    let session = fixture.authoring.session(graph).ok_or("no graph")?;
    let revision = session.revision();
    let edit = Edit::Give(Endpoint { node, pin }, Some(value));
    let applied = fixture.authoring.edit(graph).apply(revision, edit);
    applied.map_err(GraphError::message)?;
    Ok(())
}

/// A method that writes a number below zero on a member of the instance, a
/// local variable, the arguments of a call, a result, the receiver of a
/// rounding, the operand of a conversion and both sides of a comparison.
pub fn document() -> Made<Authoring> {
    let mut fixture = Fixture::new(0x2e0)?;
    let mut sum = fixture.function("sum", vec![int("a"), int("b")], vec![int("total")])?;
    let done = fixture.returns(&mut sum)?;
    let (a, b, total) = (
        fixture.port_of(sum.id, true, 0)?,
        fixture.port_of(sum.id, true, 1)?,
        fixture.port_of(sum.id, false, 0)?,
    );
    let add = fixture.place_in(sum.graph, Kind::AddInteger)?;
    fixture.connect_in(sum.graph, (sum.entry, a), (add, Pin::Left))?;
    fixture.connect_in(sum.graph, (sum.entry, b), (add, Pin::Right))?;
    fixture.connect_in(sum.graph, (add, Pin::Result), (done, total))?;
    fixture.connect_in(sum.graph, (sum.entry, Pin::Next), (done, Pin::Enter))?;

    let class = fixture.class("Below")?;
    let lift = fixture.member(class, "lift", DataType::Float, real(1.0)?)?;
    let flag = port("less", Literal::Boolean(false));
    let outputs = vec![
        port("lifted", real(0.0)?),
        port("kept", real(0.0)?),
        int("fixed"),
        int("floored"),
        port("widened", real(0.0)?),
        flag,
        int("summed"),
    ];
    let mut f = fixture.method(class, "drop_lift", vec![], outputs)?;
    let held = fixture.variable(f.id, "held", DataType::Float)?;
    let ret = fixture.returns(&mut f)?;
    let mut out = Vec::new();
    for at in 0..7 {
        out.push((ret, fixture.port_of(f.id, false, at)?));
    }
    let [lifted, kept, fixed, floored, widened, less, summed] = out[..] else {
        return Err("seven results".into());
    };
    let graph = f.graph;
    let set = fixture.place_in(graph, Kind::Set(lift))?;
    let keep = fixture.place_in(graph, Kind::Set(held))?;
    let member = fixture.place_in(graph, Kind::Get(lift))?;
    let local = fixture.place_in(graph, Kind::Get(held))?;
    let floor = fixture.place_in(graph, Kind::Floor)?;
    let widen = fixture.place_in(graph, Kind::ToFloat)?;
    let below = Kind::Relate(Relation::Less, DataType::Float);
    let compare = fixture.place_in(graph, below)?;
    let call = fixture.place_in(graph, Kind::Call(sum.id))?;
    let given = [
        ((set, Pin::Value), real(-520.0)?),
        ((keep, Pin::Value), real(-4.0)?),
        ((floor, Pin::Value), real(-3.0)?),
        ((widen, Pin::Value), Literal::Integer(-9)),
        ((compare, Pin::Left), real(-2.0)?),
        ((compare, Pin::Right), real(-1.0)?),
        (fixed, Literal::Integer(-7)),
        ((call, a), Literal::Integer(-4)),
        ((call, b), Literal::Integer(-5)),
    ];
    for (at, value) in given {
        give(&mut fixture, graph, at, value)?;
    }
    let wires = [
        ((member, Pin::Value), lifted),
        ((local, Pin::Value), kept),
        ((floor, Pin::Result), floored),
        ((widen, Pin::Result), widened),
        ((compare, Pin::Result), less),
        ((call, total), summed),
        ((f.entry, Pin::Next), (set, Pin::Enter)),
        ((set, Pin::Next), (keep, Pin::Enter)),
        ((keep, Pin::Next), (call, Pin::Enter)),
        ((call, Pin::Next), (ret, Pin::Enter)),
    ];
    for (from, to) in wires {
        fixture.connect_in(graph, from, to)?;
    }
    Ok(fixture.authoring)
}
