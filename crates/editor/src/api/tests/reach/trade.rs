//! Two columns that trade their names in one edit: a cell of another document goes on reading
//! the column it read. Its new names are said together, not one after the other.

use super::super::Outcome;
use super::fixtures::{Made, Project, blank, commit, declare, save};
use std::fs;
use visual::authoring::{PortDraft, Refactor};
use visual::graph::{Literal, SymbolId};
use visual::semantic::{ContentError, Held, Query, QueryField, Row, Table};

/// `tables.fwdoc` holds the table `Ranges`, with the columns `radius` and `pause`.
fn tables(project: &Project) -> Made<(SymbolId, [SymbolId; 2])> {
    let mut held = blank(0x7)?;
    let of = declare(&mut held, &Refactor::CreateStructure)?;
    let name = String::from("Range");
    commit(&mut held, &Refactor::Rename { id: of, name })?;
    let column = |name: &str| PortDraft {
        id: None,
        name: name.into(),
        default: Literal::Integer(0),
    };
    let fields = vec![column("radius"), column("pause")];
    commit(&mut held, &Refactor::SetFields { id: of, fields })?;
    let table = declare(&mut held, &Refactor::CreateTable(of))?;
    let name = String::from("Ranges");
    commit(&mut held, &Refactor::Rename { id: table, name })?;
    let row = Row {
        name: "Melee".into(),
        value: Literal::Record {
            of,
            fields: Box::default(),
        },
    };
    let what = Box::new(visual::semantic::Held::Table(Table {
        of,
        rows: vec![row],
        source: Default::default(),
    }));
    commit(&mut held, &Refactor::SetContent { id: table, what })?;
    let structure = held.symbols().structure(of).ok_or("no structure")?;
    let id = |at: usize| structure.fields.get(at).map(|port| port.id);
    let columns = [id(0).ok_or("no column")?, id(1).ok_or("no column")?];
    save(&project.scratch, "tables.fwdoc", &held)?;
    Ok((of, columns))
}

/// `reader.fwdoc`, which no request names, reads the column `radius`.
fn reader(project: &Project) -> Outcome {
    let mut held = blank(0x8)?;
    let id = declare(&mut held, &Refactor::CreateQuery)?;
    let mut query = Query::default();
    for (field, text) in [
        (QueryField::Generator, "annulus"),
        (QueryField::Number(0), "@Ranges.Melee.radius"),
    ] {
        query.set(field, text).map_err(ContentError::message)?;
    }
    let what = Box::new(Held::Query(query));
    commit(&mut held, &Refactor::SetContent { id, what })?;
    save(&project.scratch, "reader.fwdoc", &held)
}

#[test]
fn two_columns_that_trade_names_keep_what_another_document_reads() -> Outcome {
    let project = Project::new()?;
    let (of, [radius, pause]) = tables(&project)?;
    reader(&project)?;
    let [of, radius, pause] = [of, radius, pause].map(|held| held.number().to_string());
    let stated = project.revision("reader.fwdoc")?;
    let asked = [
        r#"{"path":"tables.fwdoc","revision":"#,
        &project.revision("tables.fwdoc")?,
        r#","upgrade":true,"edits":[{"op":"set_signature","symbol":"#,
        &of,
        r#","inputs":[{"symbol":"#,
        &radius,
        r#","name":"pause"},{"symbol":"#,
        &pause,
        r#","name":"radius"}]}],"follows":[{"path":"reader.fwdoc","revision":"#,
        &stated,
        "}]}",
    ]
    .concat();
    project.done("edit_document", &asked)?;

    let read = fs::read_to_string(project.scratch.file("reader.fwdoc"))?;
    assert!(read.contains("@Ranges.Melee.pause"), "{read}");
    assert!(!read.contains("@Ranges.Melee.radius"), "{read}");
    Ok(())
}
