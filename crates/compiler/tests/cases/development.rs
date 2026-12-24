//! Nodes that only a Debug build runs.

use super::support::*;
use compiler::{Input, compile};
use visual::document::GraphId;
use visual::graph::{DataType, Edit, Kind, Literal, NodeId, Pin};

/// Say `node` of `graph` runs in a Debug build only.
fn only_in_development(fixture: &mut Fixture, graph: GraphId, node: NodeId) -> Outcome {
    let session = fixture.authoring.session(graph).ok_or("missing graph")?;
    let revision = session.revision();
    let held = session.graph().node(node).ok_or("missing node")?;
    let mut properties = held.properties();
    properties.development = true;
    let edit = Edit::Properties(node, properties);
    let applied = fixture.authoring.edit(graph).apply(revision, edit);
    applied.map_err(|error| error.message())?;
    Ok(())
}

fn functions(fixture: &Fixture) -> Made<String> {
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let mut files = generated.files.iter();
    let file = files.find(|file| file.path == "src/functions.rs");
    Ok(file.ok_or("functions.rs was not generated")?.text.clone())
}

/// A function that prints three lines, in order.
fn three_prints(fixture: &mut Fixture) -> Made<(GraphId, Vec<NodeId>)> {
    let mut f = fixture.function("said", vec![], vec![])?;
    let ret = fixture.returns(&mut f)?;
    let mut last = f.entry;
    let mut prints = Vec::new();
    for line in ["first", "second", "third"] {
        let print = fixture.place_in(f.graph, Kind::Print)?;
        let text = fixture.literal_in(f.graph, Literal::Text(line.into()))?;
        fixture.connect_in(f.graph, (text, Pin::Value), (print, Pin::Message))?;
        fixture.connect_in(f.graph, (last, Pin::Next), (print, Pin::Enter))?;
        prints.push(print);
        last = print;
    }
    fixture.connect_in(f.graph, (last, Pin::Next), (ret, Pin::Enter))?;
    Ok((f.graph, prints))
}

#[test]
fn a_development_node_is_left_to_the_debug_build() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let (graph, prints) = three_prints(&mut fixture)?;
    assert!(!functions(&fixture)?.contains("cfg!(debug_assertions)"));
    only_in_development(&mut fixture, graph, prints[1])?;
    let text = functions(&fixture)?;
    let found = |said: &str| text.find(said).ok_or(["missing: ", &text].concat());
    let guard = found("cfg!(debug_assertions)")?;
    assert!(
        found("first")? < guard && guard < found("second")?,
        "{text}"
    );
    assert_eq!(text.matches("third").count(), 1, "{text}");
    Ok(())
}

#[test]
fn a_development_node_whose_value_is_used_is_refused_at_it() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let f = fixture.function("test", vec![], vec![])?;
    let x = port("x", Literal::Integer(1));
    let mut callee = fixture.function("given", vec![], vec![x])?;
    let ret = fixture.returns(&mut callee)?;
    fixture.connect_in(callee.graph, (callee.entry, Pin::Next), (ret, Pin::Enter))?;
    let held = fixture.variable(f.id, "held", DataType::Integer)?;
    let call = fixture.place_in(f.graph, Kind::Call(callee.id))?;
    let set = fixture.place_in(f.graph, Kind::Set(held))?;
    let out = fixture.port_of(callee.id, false, 0)?;
    let one = fixture.literal_in(callee.graph, Literal::Integer(1))?;
    fixture.connect_in(callee.graph, (one, Pin::Value), (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (call, Pin::Enter))?;
    fixture.connect_in(f.graph, (call, Pin::Next), (set, Pin::Enter))?;
    fixture.connect_in(f.graph, (call, out), (set, Pin::Value))?;
    only_in_development(&mut fixture, f.graph, call)?;
    let refused = compile(&Input::capture(&fixture.authoring, |_| None)?);
    let refused = refused.err().ok_or("it compiled")?;
    let first = refused.all().first().ok_or("nothing told")?;
    assert_eq!(first.reason.id(), "FC0032");
    Ok(())
}

#[test]
fn a_development_node_that_waits_is_refused() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Sleeper")?;
    let go = fixture.signal(class, "go", vec![])?;
    let f = fixture.method(class, "nap", vec![], vec![])?;
    let handler = fixture.place_in(f.graph, Kind::Handler(go))?;
    let delay = fixture.place_in(f.graph, Kind::Delay)?;
    fixture.connect_in(f.graph, (handler, Pin::Next), (delay, Pin::Enter))?;
    only_in_development(&mut fixture, f.graph, delay)?;
    let refused = compile(&Input::capture(&fixture.authoring, |_| None)?);
    let refused = refused.err().ok_or("it compiled")?;
    let first = refused.all().first().ok_or("nothing told")?;
    assert_eq!(first.reason.id(), "FC0032");
    Ok(())
}
