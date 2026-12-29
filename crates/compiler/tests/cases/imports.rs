//! Types and tables that another document declares.

use super::support::{Fixture, Function, Made, Outcome, port};
use compiler::{Generated, Input, Origin, Reason, compile};
use visual::authoring::{Authoring, PortDraft, Refactor};
use visual::graph::{DataType, Kind, Literal, Pin, SymbolId};
use visual::semantic::{Held, Row, Table};

struct Items {
    document: Fixture,
    structure: SymbolId,
    table: SymbolId,
    price: SymbolId,
}

/// A document that declares a table of items with one row.
fn items(price: i64) -> Made<Items> {
    let mut document = Fixture::new(1)?;
    let structure = document.declare(&Refactor::CreateStructure)?;
    let fields = vec![port("price", Literal::Integer(0))];
    document.commit(&Refactor::SetFields {
        id: structure,
        fields,
    })?;
    let table = document.declare(&Refactor::CreateTable(structure))?;
    let held = document.authoring.symbols().structure(structure);
    let id = held
        .and_then(|held| held.fields.first())
        .map(|port| port.id);
    let id = id.ok_or("no field")?;
    let mut held = Items {
        document,
        structure,
        table,
        price: id,
    };
    held.fill(price)?;
    Ok(held)
}

impl Items {
    fn fill(&mut self, price: i64) -> Outcome {
        let fields = vec![(self.price, Literal::Integer(price))];
        let row = Row {
            name: "axe".into(),
            value: Literal::Record {
                of: self.structure,
                fields: fields.into(),
            },
        };
        let what = Box::new(Held::Table(Table {
            of: self.structure,
            rows: vec![row],
            source: Default::default(),
        }));
        let id = self.table;
        self.document
            .commit(&Refactor::SetContent { id, what })
            .map(|_| ())
    }
}

/// A document that reads the price of the axe from the table of `items`.
fn reader(items: &Items) -> Made<(Fixture, SymbolId, Function)> {
    let mut reader = Fixture::new(2)?;
    let loans = items.document.authoring.lend(&[items.table]);
    let loans = loans.map_err(|error| error.message())?;
    let table = reader.declare(&Refactor::Borrow(Box::new(loans)))?;
    let held = reader.authoring.symbols().content(table);
    let of = held.and_then(|held| held.table()).map(|held| held.of);
    let of = of.ok_or("no borrowed table")?;
    let price = reader.authoring.symbols().structure(of);
    let price = price.and_then(|held| held.fields.first());
    let price = Pin::Port(price.ok_or("no borrowed field")?.id);
    let outputs: Vec<PortDraft> = vec![port("price", Literal::Integer(0))];
    let mut work = reader.function("cost", Vec::new(), outputs)?;
    let back = reader.returns(&mut work)?;
    let name = reader.literal_in(work.graph, Literal::Text("axe".into()))?;
    let row = reader.place_in(work.graph, Kind::Row(table))?;
    let split = reader.place_in(work.graph, Kind::Break(of))?;
    let out = reader.port_of(work.id, false, 0)?;
    reader.connect_in(work.graph, (name, Pin::Value), (row, Pin::Value))?;
    reader.connect_in(work.graph, (row, Pin::Result), (split, Pin::Value))?;
    reader.connect_in(work.graph, (split, price), (back, out))?;
    reader.connect_in(work.graph, (work.entry, Pin::Next), (back, Pin::Enter))?;
    Ok((reader, table, work))
}

fn built(documents: &[&Authoring]) -> Result<Generated, compiler::Refusals> {
    compile(&Input::project(documents.iter().copied())?)
}

fn text(generated: &Generated) -> String {
    let files = generated.files.iter();
    files.map(|file| &*file.text).collect()
}

#[test]
fn a_table_of_another_document_is_read_from_where_it_is_declared() -> Outcome {
    let mut items = items(70707)?;
    let (reader, table, _) = reader(&items)?;
    // It holds the shape and none of the rows.
    let held = reader.authoring.symbols().content(table);
    let held = held.and_then(|held| held.table()).ok_or("no table")?;
    assert!(held.rows.is_empty());
    let both = [&items.document.authoring, &reader.authoring];
    let first = text(&built(&both).map_err(|refused| refused.to_string())?);
    assert_eq!(first.matches("70707_i64").count(), 1, "one copy of the row");
    // A row changed where it is declared is what the reader reads.
    items.fill(90909)?;
    let both = [&items.document.authoring, &reader.authoring];
    let second = text(&built(&both).map_err(|refused| refused.to_string())?);
    assert!(second.contains("90909_i64") && !second.contains("70707_i64"));
    let reopened = reader.authoring.snapshot();
    let reopened = reopened.map_err(|error| error.message())?;
    let written = visual::document::encode(&reopened);
    let written = written.map_err(|error| error.problem.message())?;
    let read = visual::document::decode(&written);
    let read = read.map_err(|error| error.problem.message())?;
    assert_eq!(read.symbols, *reader.authoring.symbols());
    Ok(())
}

#[test]
fn what_changed_where_it_is_declared_is_taken_again_with_the_same_identity() -> Outcome {
    let mut items = items(70707)?;
    let (mut reader, table, _) = reader(&items)?;
    let fields = vec![
        visual::authoring::PortDraft {
            id: Some(items.price),
            name: "price".into(),
            default: Literal::Integer(0),
        },
        port("weight", Literal::Integer(3)),
    ];
    let id = items.structure;
    items.document.commit(&Refactor::SetFields { id, fields })?;
    let both = [&items.document.authoring, &reader.authoring];
    let refused = built(&both).err().ok_or("a stale type builds")?;
    let mut reasons = refused.all().iter().map(|refusal| &refusal.reason);
    assert!(reasons.any(|reason| *reason == Reason::StaleInterface));
    let source = &items.document.authoring;
    let open = |id| (id == source.id()).then_some(source);
    let loans = reader.authoring.stale_loans(open);
    let changed = reader.authoring.take_again(loans);
    assert!(changed.map_err(|error| error.message())?);
    let symbols = reader.authoring.symbols();
    let held = symbols.content(table).and_then(|held| held.table());
    let of = held.ok_or("the table kept its identity")?.of;
    let fields = &symbols.structure(of).ok_or("no structure")?.fields;
    assert_eq!(fields.len(), 2);
    assert!(reader.authoring.stale_loans(open).is_empty());
    let both = [&items.document.authoring, &reader.authoring];
    built(&both).map_err(|refused| refused.to_string())?;
    Ok(())
}

#[test]
fn a_change_that_would_remove_a_use_waits_for_the_author() -> Outcome {
    let mut items = items(70707)?;
    let (mut reader, _, work) = reader(&items)?;
    let fields = vec![port("weight", Literal::Integer(3))];
    let id = items.structure;
    items.document.commit(&Refactor::SetFields { id, fields })?;
    let source = &items.document.authoring;
    let open = |id| (id == source.id()).then_some(source);
    let loans = reader.authoring.stale_loans(open);
    let before = reader.authoring.snapshot();
    let before = before.map_err(|error| error.message())?;
    let changed = reader.authoring.take_again(loans.clone());
    assert!(!changed.map_err(|error| error.message())?);
    let after = reader.authoring.snapshot();
    assert_eq!(after.map_err(|error| error.message())?, before);
    let both = [&items.document.authoring, &reader.authoring];
    assert!(built(&both).is_err(), "a stale read of a lost field builds");
    // Taken by the author, the finding is where the field was used.
    for loan in loans {
        reader.commit(&Refactor::Borrow(Box::new(loan)))?;
    }
    let both = [&items.document.authoring, &reader.authoring];
    let refused = built(&both).err().ok_or("a read of no field builds")?;
    let inside = refused.all().iter().any(|refusal| {
        let origin = refusal.origin.as_ref();
        let here = matches!(origin, Some(Origin::Node { document, graph, .. })
            if *document == reader.authoring.id().number() && *graph == work.graph);
        here && refusal.reason != Reason::StaleInterface
    });
    assert!(
        inside,
        "the finding is at no node of the function that reads"
    );
    Ok(())
}

#[test]
fn a_function_that_only_reads_a_row_imports_nothing_it_does_not_use() -> Outcome {
    let items = items(70707)?;
    let (reader, _, _) = reader(&items)?;
    let both = [&items.document.authoring, &reader.authoring];
    let generated = built(&both).map_err(|refused| refused.to_string())?;
    let mut files = generated.files.iter();
    let functions = files.find(|file| file.path == "src/functions.rs");
    let text = &functions.ok_or("no functions")?.text;
    // The build of the game denies an unused import.
    assert!(text.contains("crate::contents::"), "{text}");
    assert!(!text.contains("use crate::support;"), "{text}");
    Ok(())
}

#[test]
fn a_row_with_an_enumeration_without_a_default_is_still_read() -> Outcome {
    let mut document = Fixture::new(3)?;
    let (of, cases) = document.enumeration("Flavour", &["Salty", "Sour"])?;
    let ty = DataType::Enum(of);
    let structure = document.declare(&Refactor::CreateStructure)?;
    let fields = vec![port("taste", Literal::Absent(ty))];
    let id = structure;
    document.commit(&Refactor::SetFields { id, fields })?;
    let table = document.declare(&Refactor::CreateTable(structure))?;
    let held = document.authoring.symbols().structure(structure);
    let field = held.and_then(|held| held.fields.first());
    let field = field.ok_or("no field")?.id;
    let case = *cases.get(1).ok_or("no case")?;
    let row = Row {
        name: "axe".into(),
        value: Literal::Record {
            of: structure,
            fields: vec![(field, Literal::Case { of, case })].into(),
        },
    };
    let what = Box::new(Held::Table(Table {
        of: structure,
        rows: vec![row],
        source: Default::default(),
    }));
    document.commit(&Refactor::SetContent { id: table, what })?;
    let outputs = vec![port("taste", Literal::Absent(ty))];
    let mut work = document.function("taste_of", Vec::new(), outputs)?;
    let back = document.returns(&mut work)?;
    let name = document.literal_in(work.graph, Literal::Text("axe".into()))?;
    let row = document.place_in(work.graph, Kind::Row(table))?;
    let split = document.place_in(work.graph, Kind::Break(structure))?;
    let out = document.port_of(work.id, false, 0)?;
    document.connect_in(work.graph, (name, Pin::Value), (row, Pin::Value))?;
    document.connect_in(work.graph, (row, Pin::Result), (split, Pin::Value))?;
    document.connect_in(work.graph, (split, Pin::Port(field)), (back, out))?;
    document.connect_in(work.graph, (work.entry, Pin::Next), (back, Pin::Enter))?;
    built(&[&document.authoring]).map_err(|refused| refused.to_string())?;
    Ok(())
}
