//! A table as wide as a structure may be is written out whole, and a function
//! wider than the engine binding carries is kept from the engine, and said.

use super::support::{Fixture, Function, Made, Outcome, port};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{Literal, Pin};
use visual::semantic::{Held, MAX_FIELDS, Remote, Row, Table};

/// `name`, taking `count` numbers, which does nothing with them.
fn taking(document: &mut Fixture, name: &str, count: usize) -> Made<Function> {
    let inputs = (0..count)
        .map(|index| port(&["v", &index.to_string()].concat(), Literal::Integer(0)))
        .collect();
    let mut function = document.function(name, inputs, vec![])?;
    let ret = document.returns(&mut function)?;
    document.connect_in(
        function.graph,
        (function.entry, Pin::Next),
        (ret, Pin::Enter),
    )?;
    Ok(function)
}

/// The engine binding carries at most 14 values into a method (godot-rust
/// `ParamTuple`): a function of more would not compile behind `#[func]`.
#[test]
fn a_function_wider_than_the_engine_carries_is_kept_from_the_engine_and_said() -> Outcome {
    let mut document = Fixture::new(2)?;
    taking(&mut document, "narrow", 14)?;
    taking(&mut document, "broad", 15)?;
    let class = document.class("Walker")?;
    let wide = taking(&mut document, "stride", 15)?;
    document.commit(&Refactor::SetOwner {
        id: wide.id,
        owner: Some(class),
    })?;

    let generated = compile(&Input::capture(&document.authoring, |_| None)?)?;
    let text = |path: &str| {
        let found = generated.files.iter().find(|file| file.path == path);
        found.map_or("", |file| file.text.as_str())
    };
    let (facade, classes) = (text("src/facade.rs"), text("src/classes.rs"));
    assert!(facade.contains("fn narrow("), "{facade}");
    assert!(!facade.contains("fn broad("), "{facade}");
    assert!(!classes.contains("fn stride("), "{classes}");
    // Rust and graphs still call them.
    let functions = text("src/functions.rs");
    assert!(functions.contains("pub fn broad_"), "{functions}");
    assert!(functions.contains("pub fn stride_"), "{functions}");
    let exported = |name: &str| {
        let holds = |export: &compiler::Export| matches!(export, compiler::Export::Method { name: held, .. } if held == name);
        generated.api.iter().any(holds)
    };
    assert!(exported("narrow") && !exported("broad") && !exported("stride"));
    let said: Vec<&str> = generated.warnings.iter().map(|held| held.id).collect();
    assert_eq!(said, ["FW0057", "FW0057"]);
    Ok(())
}

/// A request of another peer arrives through the engine, so a function it can
/// ask for has to be one the engine can call.
#[test]
fn a_function_peers_ask_for_is_refused_when_wider_than_the_engine_carries() -> Outcome {
    let mut document = Fixture::new(3)?;
    let class = document.class("Walker")?;
    let wide = taking(&mut document, "stride", 15)?;
    document.commit(&Refactor::SetOwner {
        id: wide.id,
        owner: Some(class),
    })?;
    document.commit(&Refactor::SetRemote {
        id: wide.id,
        remote: Some(Remote::default()),
    })?;

    let refused = compile(&Input::capture(&document.authoring, |_| None)?);
    let why = refused
        .err()
        .map_or_else(String::new, |held| held.to_string());
    assert!(why.contains("at most 14"), "{why}");
    Ok(())
}

#[test]
fn a_row_of_every_field_a_structure_may_hold_is_generated() -> Outcome {
    let mut document = Fixture::new(1)?;
    let structure = document.declare(&Refactor::CreateStructure)?;
    let fields = (0..MAX_FIELDS)
        .map(|index| port(&["f", &index.to_string()].concat(), Literal::Integer(0)))
        .collect();
    document.commit(&Refactor::SetFields {
        id: structure,
        fields,
    })?;
    let table = document.declare(&Refactor::CreateTable(structure))?;
    let held = document.authoring.symbols().structure(structure);
    let last = held.and_then(|held| held.fields.last()).map(|port| port.id);
    let last = last.ok_or("no field")?;
    let row = Row {
        name: "axe".into(),
        value: Literal::Record {
            of: structure,
            fields: vec![(last, Literal::Integer(7))].into(),
        },
    };
    let what = Box::new(Held::Table(Table {
        of: structure,
        rows: vec![row],
        source: Default::default(),
    }));
    document.commit(&Refactor::SetContent { id: table, what })?;

    let generated = compile(&Input::capture(&document.authoring, |_| None)?)?;
    let data = generated.data?;
    let end = ["pub f", &(MAX_FIELDS - 1).to_string(), ": i64,"].concat();
    assert!(data.text.contains(&end), "{end}");
    let cell = ["f", &(MAX_FIELDS - 1).to_string(), ": 7"].concat();
    assert!(data.text.contains(&cell), "{cell}");
    Ok(())
}
