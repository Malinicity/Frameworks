//! Collections held inside collections: their types, their values, the
//! declarations they reach and the schema they are written in.

use crate::support::{Fixture, Outcome};
use std::error::Error;
use visual::authoring::Refactor;
use visual::document::{Problem, decode, encode};
use visual::graph::{
    DataType, Edit, Element, GraphError, Key, Kind, Literal, LiteralError, Operation, Pin,
    SymbolId, ValueType,
};
use visual::semantic::{Scope, Symbols};

fn list(of: DataType) -> Result<DataType, Box<dyn Error>> {
    Ok(DataType::List(
        Element::of(of).ok_or("the list nests too deep")?,
    ))
}

fn map(by: Key, of: DataType) -> Result<DataType, Box<dyn Error>> {
    Ok(DataType::Map(
        by,
        Element::of(of).ok_or("the map nests too deep")?,
    ))
}

fn numbers(values: &[i64]) -> Literal {
    Literal::List {
        of: Element::Integer,
        items: values.iter().copied().map(Literal::Integer).collect(),
    }
}

fn text(value: &str) -> Literal {
    Literal::Text(value.into())
}

#[test]
fn a_collection_can_hold_collections() -> Outcome {
    let row = DataType::List(Element::Integer);
    let DataType::List(of) = list(row)? else {
        return Err("not a list".into());
    };
    assert_eq!(of.ty(), row);
    let tags = DataType::Set(Key::Integer);
    let DataType::Map(Key::Text, of) = map(Key::Text, tags)? else {
        return Err("not a map".into());
    };
    assert_eq!(of.ty(), tags);
    let table = map(Key::Boolean, list(row)?)?;
    let DataType::List(outer) = list(table)? else {
        return Err("not a list".into());
    };
    assert_eq!(outer.ty(), table);
    Ok(())
}

#[test]
fn a_type_holds_four_collections_inside_one_another_and_no_more() -> Outcome {
    let mut lists = DataType::Integer;
    for _ in 0..4 {
        lists = list(lists)?;
    }
    assert!(Element::of(lists).is_none());
    let mut around_a_set = DataType::Set(Key::Text);
    for _ in 0..3 {
        around_a_set = list(around_a_set)?;
    }
    assert!(Element::of(around_a_set).is_none());
    Ok(())
}

#[test]
fn every_level_of_a_nested_value_is_checked() -> Outcome {
    let DataType::List(of) = list(DataType::List(Element::Integer))? else {
        return Err("not a list".into());
    };
    let rows = Literal::List {
        of,
        items: [numbers(&[1, 2]), numbers(&[]), numbers(&[3])].into(),
    };
    assert_eq!(rows.admit(), Ok(()));
    let words = Literal::List {
        of: Element::Text,
        items: [text("two")].into(),
    };
    let mixed = Literal::List {
        of,
        items: [numbers(&[1]), words].into(),
    };
    assert_eq!(mixed.admit(), Err(LiteralError::Mismatch));
    let smuggled = Literal::List {
        of,
        items: [Literal::List {
            of: Element::Integer,
            items: [text("three")].into(),
        }]
        .into(),
    };
    assert_eq!(smuggled.admit(), Err(LiteralError::Mismatch));
    Ok(())
}

#[test]
fn a_nested_type_is_named_from_the_outside_in() -> Outcome {
    let symbols = Symbols::default();
    let grid = list(DataType::List(Element::Integer))?;
    assert_eq!(symbols.type_name(grid), "list<list<i64>>");
    let series = map(Key::Text, DataType::List(Element::Float))?;
    assert_eq!(symbols.type_name(series), "map<String, list<f64>>");
    let pages = list(map(Key::Text, DataType::Set(Key::Integer))?)?;
    assert_eq!(symbols.type_name(pages), "list<map<String, set<i64>>>");
    Ok(())
}

#[test]
fn a_nested_value_is_typed_and_read_back() -> Outcome {
    let symbols = Symbols::default();
    let cases = [
        (list(DataType::List(Element::Integer))?, "[[1, 2], [], [3]]"),
        (
            map(Key::Text, DataType::List(Element::Text))?,
            "[\"a\": [\"x, y\"], \"b\": []]",
        ),
        (list(DataType::Set(Key::Text))?, "[[\"a\", \"b\"]]"),
    ];
    for (ty, typed) in cases {
        let value = symbols
            .parse_value(ty, typed)
            .map_err(LiteralError::message)?;
        assert_eq!(value.data_type(), ty);
        assert_eq!(value.admit(), Ok(()));
        assert_eq!(symbols.value_text(&value), typed);
    }
    Ok(())
}

#[test]
fn an_operation_on_a_list_of_lists_takes_a_list_as_its_item() -> Outcome {
    let row = DataType::List(Element::Integer);
    let grid = list(row)?;
    let mut fixture = Fixture::new()?;
    let append = fixture.place(Kind::Collection(Operation::Append, grid))?;
    let session = fixture.authoring.session(fixture.main);
    let node = session.and_then(|session| session.graph().node(append));
    let contract = node.ok_or("missing node")?.contract();
    let item = contract
        .inputs()
        .iter()
        .find(|spec| spec.ty == ValueType::Data(row))
        .map(|spec| spec.pin)
        .ok_or("no input takes a row")?;
    let number = fixture.place(Kind::Literal(DataType::Integer))?;
    assert!(
        fixture
            .connect((number, Pin::Value), (append, item))
            .is_err()
    );
    let rows = fixture.place(Kind::Literal(row))?;
    fixture.connect((rows, Pin::Value), (append, item))?;
    assert_eq!(fixture.links(), 1);
    Ok(())
}

#[test]
fn a_nested_value_survives_saving() -> Outcome {
    let mut fixture = Fixture::new()?;
    let ty = map(Key::Text, DataType::List(Element::Integer))?;
    let node = fixture.place(Kind::Literal(ty))?;
    let DataType::Map(_, of) = ty else {
        return Err("not a map".into());
    };
    let value = Literal::Map {
        key: Key::Text,
        of,
        entries: [
            (text("even"), numbers(&[2, 4])),
            (text("none yet"), numbers(&[])),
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
fn a_document_is_written_in_schema_six_only_when_something_nests() -> Outcome {
    let mut flat = Fixture::new()?;
    flat.place(Kind::Literal(DataType::List(Element::Integer)))?;
    assert_eq!(flat.snapshot()?.schema(), 4);

    let grid = list(DataType::List(Element::Integer))?;
    let mut node = Fixture::new()?;
    node.place(Kind::Literal(grid))?;
    assert_eq!(node.snapshot()?.schema(), 6);

    let mut operation = Fixture::new()?;
    operation.place(Kind::Collection(Operation::Length, grid))?;
    assert_eq!(operation.snapshot()?.schema(), 6);

    let mut member = Fixture::new()?;
    member.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: grid,
    })?;
    assert_eq!(member.snapshot()?.schema(), 6);
    Ok(())
}

#[test]
fn an_older_schema_cannot_claim_a_nested_type() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Literal(list(DataType::List(Element::Integer))?))?;
    let written = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
    let older = written.replacen("frameworks-document 6", "frameworks-document 5", 1);
    assert_ne!(older, written);
    let refused = decode(&older).map(|_| ()).map_err(|error| error.problem);
    assert_eq!(refused, Err(Problem::UnknownName));
    Ok(())
}

#[test]
fn a_type_word_nested_past_the_limit_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Literal(DataType::List(Element::Integer)))?;
    let written = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
    let mut word = String::from(":");
    for _ in 0..20_000 {
        word.push_str("list:");
    }
    let hostile = written.replace(":list:", &word);
    assert_ne!(hostile, written);
    assert!(decode(&hostile).is_err());
    Ok(())
}

#[test]
fn a_declaration_used_only_inside_nesting_is_still_in_use() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    let kind = fixture.declare(&Refactor::CreateEnumeration)?;
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: list(list(DataType::Struct(info))?)?,
    })?;
    fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: list(map(Key::Enum(kind), DataType::Integer)?)?,
    })?;
    let plan = fixture.plan(&Refactor::Delete(info))?;
    assert_eq!(plan.impact().types, 1);
    let plan = fixture.plan(&Refactor::Delete(kind))?;
    assert_eq!(plan.impact().types, 1);
    Ok(())
}

#[test]
fn renaming_identities_reaches_every_level() -> Outcome {
    let inner = map(
        Key::Enum(SymbolId::new(7)),
        DataType::Struct(SymbolId::new(9)),
    )?;
    let ty = map(Key::Enum(SymbolId::new(5)), list(inner)?)?;
    let moved = ty.renamed(|id| SymbolId::new(id.number() + 100));
    let mut found: Vec<u32> = moved.nominals().map(SymbolId::number).collect();
    found.sort_unstable();
    assert_eq!(found, [105, 107, 109]);
    Ok(())
}
