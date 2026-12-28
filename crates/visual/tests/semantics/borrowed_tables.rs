//! A table of another document: held by its shape, read-only, kept in the file
//! and carried by a merge.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{Authoring, Refactor, StructureError};
use visual::document::{DocumentData, Proposal, SCHEMA_VERSION, decode, differences, encode};
use visual::graph::SymbolId;
use visual::semantic::{Held, Row, Table};

/// A document of items, and another one before and after it took their table.
fn borrowed() -> Made<(Fixture, DocumentData, Fixture, SymbolId)> {
    let mut items = Fixture::numbered(1)?;
    let item = items.declare(&Refactor::CreateStructure)?;
    let fields = vec![field("price", visual::graph::Literal::Integer(0))];
    items.plan_commit(&Refactor::SetFields { id: item, fields })?;
    let table = items.declare(&Refactor::CreateTable(item))?;
    let mut reader = Fixture::numbered(2)?;
    let before = reader.snapshot()?;
    let loans = items.authoring.lend(&[table]);
    let loans = loans.map_err(StructureError::message)?;
    let table = reader.declare(&Refactor::Borrow(Box::new(loans)))?;
    Ok((items, before, reader, table))
}

fn held(authoring: &Authoring, id: SymbolId) -> Made<&Table> {
    let content = authoring.symbols().content(id);
    Ok(content
        .and_then(|held| held.table())
        .ok_or("no borrowed table")?)
}

#[test]
fn it_holds_no_rows_and_none_can_be_written_here() -> Outcome {
    let (_, _, reader, table) = borrowed()?;
    let now = held(&reader.authoring, table)?;
    assert!(now.rows.is_empty() && !now.source.is_here());
    let row = Row {
        name: "axe".into(),
        value: visual::graph::Literal::Record {
            of: now.of,
            fields: Box::default(),
        },
    };
    let what = Box::new(Held::Table(Table {
        rows: vec![row],
        ..now.clone()
    }));
    let edit = reader
        .authoring
        .plan(&Refactor::SetContent { id: table, what });
    assert_eq!(edit.err(), Some(StructureError::DeclaredElsewhere));
    let name = "Other".into();
    let rename = reader.authoring.plan(&Refactor::Rename { id: table, name });
    assert_eq!(rename.err(), Some(StructureError::DeclaredElsewhere));
    let copy = reader.authoring.plan(&Refactor::Duplicate(table));
    assert_eq!(copy.err(), Some(StructureError::DeclaredElsewhere));
    Ok(())
}

#[test]
fn the_file_and_a_merge_keep_where_it_is_declared() -> Outcome {
    let (_, before, reader, table) = borrowed()?;
    let after = reader.snapshot()?;
    let written = encode(&after).map_err(|error| error.problem.message())?;
    let read = decode(&written).map_err(|error| error.problem.message())?;
    assert_eq!(read.symbols, after.symbols);
    // A build from before it refuses the file by its version.
    assert_eq!(after.schema(), SCHEMA_VERSION);
    assert!(!differences(&before, &after).is_empty());
    let proposal = Proposal::new(&before, &before, &after);
    let proposal = proposal.map_err(visual::document::MergeError::message)?;
    let merged = proposal.resolve(&[]).map_err(|error| error.message())?;
    let merged = Authoring::restore(&merged).map_err(|error| error.message())?;
    assert_eq!(held(&merged, table)?, held(&reader.authoring, table)?);
    Ok(())
}
