//! What a lookup that finds nothing hands out, for elements no value can be
//! made up of.

use super::support::*;
use compiler::{Input, compile};
use visual::graph::{DataType, Element, Kind, Literal, Operation, Pin};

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
