//! A structure is as wide as a real table needs; a signature side stays as
//! narrow as a node.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{CaseDraft, PortDraft, Refactor};
use visual::document::{decode, encode};
use visual::graph::{DataType, Edit, Endpoint, Kind, Literal, Pin};
use visual::semantic::{Held, MAX_FIELDS, MAX_ROWS, Row, Source, Table};

fn columns(count: usize) -> Vec<PortDraft> {
    let named = |index: usize| {
        let name = ["f", &index.to_string()].concat();
        field(&name, Literal::Integer(0))
    };
    (0..count).map(named).collect()
}

fn refused(fixture: &Fixture, refactor: &Refactor) -> Made<String> {
    match fixture.plan(refactor) {
        Ok(_) => Err("the edit was admitted".into()),
        Err(error) => Ok(error.to_string()),
    }
}

#[test]
fn a_structure_of_256_fields_is_wired_given_and_read_back() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    fixture.plan_commit(&Refactor::SetFields {
        id: info,
        fields: columns(256),
    })?;
    let source = fixture.place(Kind::Literal(DataType::Integer))?;
    let make = fixture.place(Kind::Make(info))?;
    let held = fixture.authoring.symbols().structure(info);
    let ids: Vec<_> = held
        .into_iter()
        .flat_map(|item| item.fields.iter().map(|port| port.id))
        .collect();
    assert_eq!(ids.len(), 256);
    // Many are connected and many hold a value of their own, the last field
    // included. The undo history of the fixture does not take 256 edits.
    let wired = ids.iter().take(99).chain(ids.last());
    for id in wired {
        fixture.connect((source, Pin::Value), (make, Pin::Port(*id)))?;
    }
    for id in ids.iter().skip(99).take(100) {
        let input = Endpoint {
            node: make,
            pin: Pin::Port(*id),
        };
        let value = Some(Literal::Integer(1));
        fixture
            .edit(Edit::Give(input, value))
            .map_err(visual::graph::GraphError::message)?;
    }
    assert_eq!(fixture.links(), 100);

    let text = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
    let data = decode(&text).map_err(|error| error.problem.message())?;
    let again = encode(&data).map_err(|error| error.problem.message())?;
    assert_eq!(again, text);
    Ok(())
}

#[test]
fn a_structure_past_256_fields_is_refused_and_says_so() -> Outcome {
    let mut fixture = Fixture::new()?;
    let info = fixture.declare(&Refactor::CreateStructure)?;
    let over = Refactor::SetFields {
        id: info,
        fields: columns(257),
    };
    let message = refused(&fixture, &over)?;
    let said = ["at most ", &MAX_FIELDS.to_string(), " fields"].concat();
    assert_eq!(MAX_FIELDS, 256);
    assert!(message.contains(&said), "{message}");
    Ok(())
}

/// A case for every value a byte can number, as a game's enemy moves or card keywords may
/// need, and no more.
#[test]
fn an_enumeration_of_256_cases_is_switched_on_and_read_back() -> Outcome {
    let mut fixture = Fixture::new()?;
    let kind = fixture.declare(&Refactor::CreateEnumeration)?;
    let cases = |count: usize| {
        let named = |index: usize| CaseDraft {
            id: None,
            name: ["Case", &index.to_string()].concat(),
        };
        Refactor::SetCases {
            id: kind,
            cases: (0..count).map(named).collect(),
        }
    };
    let over = refused(&fixture, &cases(257))?;
    assert!(over.contains("at most 256 cases"), "{over}");
    fixture.plan_commit(&cases(256))?;
    fixture.place(Kind::Switch(kind))?;
    let text = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
    let data = decode(&text).map_err(|error| error.problem.message())?;
    let again = encode(&data).map_err(|error| error.problem.message())?;
    assert_eq!(again, text);
    // More than 64 cases say so to a reader that cannot hold them.
    assert_eq!(data.schema(), 29);
    Ok(())
}

#[test]
fn a_table_of_4096_rows_is_read_back_and_one_more_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    let of = fixture.declare(&Refactor::CreateStructure)?;
    let table = fixture.declare(&Refactor::CreateTable(of))?;
    let rows = |count: usize| {
        let row = |index: usize| Row {
            name: ["row", &index.to_string()].concat().into(),
            value: Literal::Record {
                of,
                fields: Box::default(),
            },
        };
        let what = Box::new(Held::Table(Table {
            of,
            rows: (0..count).map(row).collect(),
            source: Source::Here,
        }));
        Refactor::SetContent { id: table, what }
    };
    assert_eq!(MAX_ROWS, 4096);
    let over = refused(&fixture, &rows(4097))?;
    assert!(over.contains("at most 4096 rows"), "{over}");
    for count in [4095, 4096] {
        fixture.plan_commit(&rows(count))?;
        let text = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
        let data = decode(&text).map_err(|error| error.problem.message())?;
        assert_eq!(data, fixture.snapshot()?);
    }
    Ok(())
}

#[test]
fn a_signature_side_does_not_grow_as_wide_as_a_structure() -> Outcome {
    let mut fixture = Fixture::new()?;
    // A function of the document itself; one of a class holds 32 (`admission`).
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let over = Refactor::SetSignature {
        id: function,
        inputs: columns(65),
        outputs: Vec::new(),
    };
    let message = refused(&fixture, &over)?;
    assert!(message.contains("64 in a function"), "{message}");
    Ok(())
}
