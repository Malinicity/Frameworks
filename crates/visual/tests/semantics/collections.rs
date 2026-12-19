//! Lists, sets and maps: the contracts of their operations, the values they
//! admit and the deterministic form they are stored in.

use crate::support::{Fixture, Outcome, field};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::{
    DataType, Edit, Element, GraphError, Key, Kind, Literal, LiteralError, Operation, Pin,
    ValueType,
};
use visual::semantic::{MAX_PORTS, Scope};

const NUMBERS: DataType = DataType::List(Element::Integer);
const NAMES: DataType = DataType::Set(Key::Text);
const SCORES: DataType = DataType::Map(Key::Text, Element::Integer);

fn text(value: &str) -> Literal {
    Literal::Text(value.into())
}

#[test]
fn every_admitted_operation_has_a_contract() -> Outcome {
    let mut fixture = Fixture::new()?;
    let mut placed = 0;
    let texts = DataType::List(Element::Text);
    for ty in [
        NUMBERS,
        NAMES,
        SCORES,
        texts,
        DataType::Text,
        DataType::Float,
    ] {
        for operation in Operation::ALL.into_iter().filter(|op| op.admits(ty)) {
            fixture.place(Kind::Collection(operation, ty))?;
            placed += 1;
        }
    }
    assert!(placed > 12);
    assert_eq!(fixture.nodes(), placed);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn an_operation_that_the_type_does_not_have_cannot_be_placed() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = Kind::Collection(Operation::Union, NUMBERS);
    assert!(fixture.place(kind).is_err());
    assert_eq!(fixture.nodes(), 0);
    Ok(())
}

#[test]
fn a_lookup_reports_whether_it_found_the_key() -> Outcome {
    let mut fixture = Fixture::new()?;
    let lookup = fixture.place(Kind::Collection(Operation::Get, SCORES))?;
    let session = fixture.authoring.session(fixture.main);
    let node = session.and_then(|session| session.graph().node(lookup));
    let contract = node.ok_or("missing node")?.contract();
    let found = contract.output(Pin::Found).map(|spec| spec.ty);
    assert_eq!(found, Some(ValueType::BOOLEAN));
    Ok(())
}

#[test]
fn collections_of_different_elements_do_not_connect() -> Outcome {
    let mut fixture = Fixture::new()?;
    let texts = DataType::List(Element::Text);
    let source = fixture.place(Kind::Literal(texts))?;
    let length = fixture.place(Kind::Collection(Operation::Length, NUMBERS))?;
    let session = fixture.authoring.session(fixture.main);
    let node = session.and_then(|session| session.graph().node(length));
    let input = node.and_then(|node| node.contract().inputs().first().map(|s| s.pin));
    let input = input.ok_or("missing input")?;
    assert!(
        fixture
            .connect((source, Pin::Value), (length, input))
            .is_err()
    );
    assert_eq!(fixture.links(), 0);
    Ok(())
}

#[test]
fn sets_and_map_keys_must_be_stored_sorted_and_unique() {
    let unordered = Literal::Set {
        of: Key::Text,
        items: [text("b"), text("a")].into(),
    };
    assert_eq!(unordered.admit(), Err(LiteralError::Order));
    let repeated = Literal::Map {
        key: Key::Text,
        of: Element::Integer,
        entries: [
            (text("a"), Literal::Integer(1)),
            (text("a"), Literal::Integer(2)),
        ]
        .into(),
    };
    assert_eq!(repeated.admit(), Err(LiteralError::Order));
}

#[test]
fn a_list_of_the_wrong_element_is_refused() {
    let mixed = Literal::List {
        of: Element::Integer,
        items: [Literal::Integer(1), text("two")].into(),
    };
    assert_eq!(mixed.admit(), Err(LiteralError::Mismatch));
}

#[test]
fn a_refused_value_leaves_the_node_as_it_was() -> Outcome {
    let mut fixture = Fixture::new()?;
    let node = fixture.place(Kind::Literal(NAMES))?;
    let unordered = Literal::Set {
        of: Key::Text,
        items: [text("b"), text("a")].into(),
    };
    let result = fixture.edit(Edit::Literal(node, unordered));
    assert_eq!(result, Err(GraphError::InvalidLiteral));
    assert_eq!(fixture.literal(node), Some(Literal::default_of(NAMES)));
    Ok(())
}

#[test]
fn collection_values_are_written_the_same_way_every_time() -> Outcome {
    let mut fixture = Fixture::new()?;
    let node = fixture.place(Kind::Literal(SCORES))?;
    let value = Literal::Map {
        key: Key::Text,
        of: Element::Integer,
        entries: [
            (text("armor"), Literal::Integer(4)),
            (text("speed \"fast\""), Literal::Integer(-2)),
        ]
        .into(),
    };
    fixture
        .edit(Edit::Literal(node, value))
        .map_err(GraphError::message)?;
    let data = fixture.snapshot()?;
    let written = encode(&data).map_err(|error| error.problem.message())?;
    let read = decode(&written).map_err(|error| error.problem.message())?;
    assert_eq!(read, data);
    let again = encode(&read).map_err(|error| error.problem.message())?;
    assert_eq!(again, written);
    Ok(())
}

#[test]
fn a_list_of_a_structure_keeps_the_structure_declared() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    let of = Element::of(DataType::Struct(info)).ok_or("structures are elements")?;
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::List(of),
    })?;
    let plan = fixture.plan(&Refactor::Delete(info))?;
    assert_eq!(plan.impact().types, 1);
    assert!(plan.impact().is_destructive());
    Ok(())
}

#[test]
fn the_widest_declared_node_connects_every_input() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    let fields = (0..MAX_PORTS)
        .map(|index| {
            let mut name = String::from("f");
            name.push_str(&index.to_string());
            field(&name, Literal::Integer(0))
        })
        .collect();
    fixture.plan_commit(&Refactor::SetFields { id: info, fields })?;
    let source = fixture.place(Kind::Literal(DataType::Integer))?;
    let make = fixture.place(Kind::Make(info))?;
    let declared = fixture.authoring.symbols().structure(info);
    let ids: Vec<_> = declared
        .into_iter()
        .flat_map(|item| item.fields.iter().map(|field| field.id))
        .collect();
    for id in ids {
        fixture.connect((source, Pin::Value), (make, Pin::Port(id)))?;
    }
    assert_eq!(fixture.links(), MAX_PORTS);
    fixture.undo()?;
    fixture.redo()?;
    assert_eq!(fixture.links(), MAX_PORTS);
    Ok(())
}

#[test]
fn a_value_is_typed_and_read_back_by_name() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    fixture.plan_commit(&Refactor::SetFields {
        id: info,
        fields: Vec::from([
            field("amount", Literal::default_of(DataType::Float)),
            field("tag", text("")),
        ]),
    })?;
    let symbols = fixture.authoring.symbols();
    let cases = [
        (NUMBERS, "[3, 1, 2]"),
        (NAMES, "[\"a, b\", \"c\"]"),
        (SCORES, "[\"armor\": 4, \"speed\": -2]"),
        (DataType::Struct(info), "{ amount: 12.5, tag: \"crit\" }"),
    ];
    for (ty, typed) in cases {
        let value = symbols
            .parse_value(ty, typed)
            .map_err(LiteralError::message)?;
        assert_eq!(symbols.value_text(&value), typed);
    }
    Ok(())
}

#[test]
fn a_typed_value_that_does_not_fit_is_refused() {
    let symbols = visual::semantic::Symbols::default();
    assert!(symbols.parse_value(NUMBERS, "[1, two]").is_err());
    assert!(symbols.parse_value(NUMBERS, "[1, 2").is_err());
    assert!(symbols.parse_value(NAMES, "[\"a\", \"a\"]").is_err());
}
