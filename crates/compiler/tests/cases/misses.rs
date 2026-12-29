//! What a lookup that finds nothing hands out, for elements no value can be
//! made up of.

use super::support::*;
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{DataType, Element, Kind, Literal, Operation, Pin};
use visual::semantic::Visibility;

#[test]
fn a_missed_object_is_none_and_a_missed_enumeration_is_its_first_case() -> Outcome {
    let mut fixture = Fixture::new(4)?;
    let class = fixture.class("Target")?;
    let (colour, cases) = fixture.enumeration("Colour", &["Red", "Green"])?;
    let green = *cases.last().ok_or("no case")?;
    let outputs = vec![
        port("found", Literal::Null(class)),
        port(
            "shade",
            Literal::Case {
                of: colour,
                case: green,
            },
        ),
    ];
    let mut f = fixture.function("pick", vec![], outputs)?;
    let ret = fixture.returns(&mut f)?;
    let elements = [Element::Object(class), Element::Enum(colour)];
    for (at, element) in elements.into_iter().enumerate() {
        let ty = DataType::List(element);
        let name = ["list_", &at.to_string()].concat();
        let list = fixture.variable(f.id, &name, ty)?;
        let read = fixture.place_in(f.graph, Kind::Get(list))?;
        let get = fixture.place_in(f.graph, Kind::Collection(Operation::Get, ty))?;
        let result = fixture.port_of(f.id, false, at)?;
        fixture.connect_in(f.graph, (read, Pin::Value), (get, Pin::Value))?;
        fixture.connect_in(f.graph, (get, Pin::Item), (ret, result))?;
    }
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;

    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;

    let functions = generated
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs")
        .ok_or("functions.rs was not generated")?;
    let text = &functions.text;
    // The misses of both lookups: no object, and the case declared first.
    assert!(text.contains("::Ref::null(); "), "{text}");
    assert!(text.contains("::Red"), "{text}");
    assert!(!text.contains("::Green"), "{text}");
    Ok(())
}

/// A structure with such fields has no default of its own either: a miss
/// hands out one with no object and the first case, at any depth.
#[test]
fn a_missed_structure_fills_in_its_objects_and_enumerations() -> Outcome {
    let mut fixture = Fixture::new(5)?;
    let class = fixture.class("Target")?;
    let (colour, _) = fixture.enumeration("Colour", &["Red", "Green"])?;
    let inner = fixture.declare(&Refactor::CreateStructure)?;
    let fields = vec![port("source", Literal::Absent(DataType::Object(class)))];
    fixture.commit(&Refactor::SetFields { id: inner, fields })?;
    let blow = fixture.declare(&Refactor::CreateStructure)?;
    fixture.commit(&Refactor::Rename {
        id: blow,
        name: "Blow".into(),
    })?;
    let fields = vec![
        port("from", Literal::default_of(DataType::Struct(inner))),
        port("shade", Literal::Absent(DataType::Enum(colour))),
    ];
    fixture.commit(&Refactor::SetFields { id: blow, fields })?;

    let empty = Literal::default_of(DataType::Struct(blow));
    let mut hurt = fixture.function("take_damage", vec![port("info", empty)], vec![])?;
    let info = fixture.port_of(hurt.id, true, 0)?;
    let done = fixture.returns(&mut hurt)?;
    fixture.connect_in(hurt.graph, (hurt.entry, Pin::Next), (done, Pin::Enter))?;

    let takes = vec![port(
        "blows",
        Literal::default_of(DataType::List(Element::Struct(blow))),
    )];
    let mut taker = fixture.function("land", takes, vec![])?;
    let taken = fixture.port_of(taker.id, true, 0)?;
    let ty = DataType::List(Element::Struct(blow));
    let got = fixture.place_in(taker.graph, Kind::Collection(Operation::Get, ty))?;
    let call = fixture.place_in(taker.graph, Kind::Call(hurt.id))?;
    let ret = fixture.returns(&mut taker)?;
    fixture.connect_in(taker.graph, (taker.entry, taken), (got, Pin::Value))?;
    fixture.connect_in(taker.graph, (got, Pin::Item), (call, info))?;
    fixture.connect_in(taker.graph, (taker.entry, Pin::Next), (call, Pin::Enter))?;
    fixture.connect_in(taker.graph, (call, Pin::Next), (ret, Pin::Enter))?;

    let whole = Literal::default_of(DataType::Struct(blow));
    let last = fixture.member(class, "last", DataType::Struct(blow), whole)?;
    fixture.commit(&Refactor::SetVisibility {
        id: last,
        visibility: Visibility::Private,
    })?;
    compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    Ok(())
}
