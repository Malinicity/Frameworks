//! What a debugger can read while it is stopped in the generated code.

use super::support::*;
use compiler::{Generated, Input, Label, Origin, Readable, compile};
use visual::graph::{DataType, Element, Kind, Literal, NodeId, Pin};

/// The values the stop at `node` offers, as the node and pin each is of.
fn offered(generated: &Generated, node: NodeId) -> Vec<(NodeId, Label)> {
    let of = |site| match generated.map.sites.get(site) {
        Some(Origin::Node { node, .. }) => Some(*node),
        _ => None,
    };
    let held = |readable: &Readable| {
        let mut stops = readable.stops.iter();
        let (_, values) = stops.find(|(site, _)| of(**site) == Some(node))?;
        let values = values.iter().filter_map(|at| {
            let value = readable.values.get(usize::try_from(*at).ok()?)?;
            Some((of(value.site)?, value.label))
        });
        Some(values.collect::<Vec<_>>())
    };
    generated
        .map
        .readable
        .iter()
        .filter_map(held)
        .flatten()
        .collect()
}

#[test]
fn a_stop_offers_what_was_worked_out_before_it() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let int = |name| port(name, Literal::Integer(0));
    let mut f = fixture.function("sum", vec![int("a")], vec![int("out")])?;
    let ret = fixture.returns(&mut f)?;
    let a = fixture.port_of(f.id, true, 0)?;
    let out = fixture.port_of(f.id, false, 0)?;
    let add = fixture.place_in(f.graph, Kind::AddInteger)?;
    let print = fixture.place_in(f.graph, Kind::Print)?;
    let text = fixture.literal_in(f.graph, Literal::Text("here".into()))?;
    fixture.connect_in(f.graph, (f.entry, a), (add, Pin::Left))?;
    fixture.connect_in(f.graph, (f.entry, a), (add, Pin::Right))?;
    fixture.connect_in(f.graph, (text, Pin::Value), (print, Pin::Message))?;
    fixture.connect_in(f.graph, (add, Pin::Result), (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (print, Pin::Enter))?;
    fixture.connect_in(f.graph, (print, Pin::Next), (ret, Pin::Enter))?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let parameter = (f.entry, Label::Output(a));
    let sum = (add, Label::Output(Pin::Result));
    let before = offered(&generated, print);
    assert!(before.contains(&parameter), "{before:?}");
    assert!(!before.contains(&sum), "not worked out yet: {before:?}");
    let after = offered(&generated, ret);
    assert!(after.contains(&parameter), "{after:?}");
    // The range of each record is that of its function in the finished file.
    let file = generated
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs");
    let text = &file.ok_or("functions.rs was not generated")?.text;
    for readable in &generated.map.readable {
        let range = usize::try_from(readable.start)?..usize::try_from(readable.end)?;
        let body = text.get(range).ok_or("outside the file")?;
        assert!(body.trim_start().starts_with("pub fn "), "{body}");
    }
    Ok(())
}

#[test]
fn what_the_frame_cannot_give_is_written_by_the_game_in_a_debug_build_only() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let text = port("said", Literal::Text("".into()));
    let items = port(
        "items",
        Literal::default_of(DataType::List(Element::Integer)),
    );
    let count = port("count", Literal::Integer(0));
    let f = fixture.function("say", vec![text, items, count], Vec::new())?;
    let said = fixture.port_of(f.id, true, 0)?;
    let print = fixture.place_in(f.graph, Kind::Print)?;
    fixture.connect_in(f.graph, (f.entry, said), (print, Pin::Message))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (print, Pin::Enter))?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let readable = generated.map.readable.first().ok_or("nothing to read")?;
    let typed: Vec<(&str, bool)> = readable
        .values
        .iter()
        .map(|held| (held.ty.as_str(), held.scalar.is_some()))
        .collect();
    for wanted in [("String", false), ("Array[int]", false), ("int", true)] {
        assert!(typed.contains(&wanted), "{wanted:?} in {typed:?}");
    }
    let file = generated
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs");
    let text = &file.ok_or("functions.rs was not generated")?.text;
    let written: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("crate::shows::"))
        .collect();
    assert!(!written.is_empty(), "{text}");
    // Release compiles none of it: every statement is behind the profile.
    for line in written {
        let statements = line.matches("crate::shows::").count();
        let gated = line.matches("#[cfg(debug_assertions)]").count();
        assert!(gated >= statements, "{line}");
    }
    let library = generated
        .files
        .iter()
        .find(|file| file.path == "src/lib.rs");
    let library = &library.ok_or("no root")?.text;
    assert!(library.contains("#[cfg(debug_assertions)]\npub mod shows;"));
    Ok(())
}

#[test]
fn the_stop_where_a_function_begins_offers_only_what_it_was_given() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let int = |name| port(name, Literal::Integer(0));
    let class = fixture.class("Keeper")?;
    let held = fixture.member(class, "held", DataType::Integer, Literal::Integer(0))?;
    let f = fixture.method(class, "keep", vec![int("a")], Vec::new())?;
    let a = fixture.port_of(f.id, true, 0)?;
    let set = fixture.place_in(f.graph, Kind::Set(held))?;
    let get = fixture.place_in(f.graph, Kind::Get(held))?;
    let add = fixture.place_in(f.graph, Kind::AddInteger)?;
    let again = fixture.place_in(f.graph, Kind::Set(held))?;
    fixture.connect_in(f.graph, (f.entry, a), (set, Pin::Value))?;
    fixture.connect_in(f.graph, (get, Pin::Value), (add, Pin::Left))?;
    fixture.connect_in(f.graph, (add, Pin::Result), (again, Pin::Value))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (set, Pin::Enter))?;
    fixture.connect_in(f.graph, (set, Pin::Next), (again, Pin::Enter))?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    // The line that enters the function, which the debugger reports there.
    let file = generated
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs");
    let text = &file.ok_or("functions.rs was not generated")?.text;
    let (_, after) = text.split_once("support::enter(").ok_or("not entered")?;
    let (number, _) = after.split_once(')').ok_or("unfinished")?;
    let number: u32 = number.parse()?;
    let readable = generated.map.readable.first().ok_or("nothing to read")?;
    let mut stops = readable.stops.iter();
    let (_, entered) = stops
        .find(|(site, _)| site.number() == number)
        .ok_or("the line is no stop")?;
    assert!(!entered.is_empty(), "what it was given can be read");
    for at in entered {
        let value = readable
            .values
            .get(usize::try_from(*at)?)
            .ok_or("no value")?;
        assert!(
            value.local.starts_with('p'),
            "not worked out yet: {value:?}"
        );
    }
    Ok(())
}
