//! A table and a structure of another document, over the machine interface.

use super::{Outcome, Permission, Permissions, open, project, reader};
use crate::api::access::Workspace;
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use visual::authoring::{Authoring, PortDraft, Refactor};
use visual::document::{DocumentId, encode};
use visual::graph::{Literal, Session, SymbolId};
use visual::semantic::{Act, Beat, Dialogue, Held, Row, Table, Then};

type Made<T> = Result<T, Box<dyn Error>>;

fn commit(held: &mut Authoring, refactor: &Refactor) -> Made<visual::authoring::Outcome> {
    let plan = held.plan(refactor).map_err(|error| error.message())?;
    Ok(held.commit(plan).map_err(|error| error.message())?)
}

fn save(scratch: &Scratch, name: &str, held: &Authoring) -> Outcome {
    let data = held.snapshot().map_err(|error| error.message())?;
    let written = encode(&data).map_err(|_| "not encoded")?;
    fs::write(scratch.file(name), written)?;
    Ok(())
}

fn done(workspace: &Workspace, verb: &str, params: &str) -> Made<Json> {
    let asked = [
        r#"{"version":1,"id":"b","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat();
    let response = crate::api::answer(workspace, asked.as_bytes());
    let written = response.write(workspace.limits().response).text;
    let answered = parse_json(&written).ok_or("no answer")?;
    let result = answered
        .get("receipt")
        .and_then(|held| held.get("result"))
        .cloned();
    result.ok_or_else(|| written.into())
}

fn blank(id: u128) -> Made<Authoring> {
    let session = Session::new(64, 64).map_err(|error| error.message())?;
    let made = Authoring::new(DocumentId::new(id), [(Box::from("Main"), session)]);
    Ok(made.map_err(|error| error.message())?)
}

fn fields(held: &mut Authoring, id: SymbolId, names: &[&str]) -> Outcome {
    let port = |name: &&str| PortDraft {
        id: None,
        name: String::from(*name),
        default: Literal::Integer(0),
    };
    let fields = names.iter().map(port).collect();
    commit(held, &Refactor::SetFields { id, fields })?;
    Ok(())
}

#[test]
fn a_table_of_another_document_is_imported_and_followed() -> Outcome {
    let scratch = project()?;
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let mut loot = blank(0xD)?;
    let row = commit(&mut loot, &Refactor::CreateStructure)?.symbol;
    let row = row.ok_or("no structure")?;
    fields(&mut loot, row, &["wide"])?;
    let table = commit(&mut loot, &Refactor::CreateTable(row))?.symbol;
    let table = table.ok_or("no table")?;
    save(&scratch, "loot.fwdoc", &loot)?;
    save(&scratch, "hall.fwdoc", &blank(0xA)?)?;

    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    let asking = reader(&scratch)?;
    let read = done(&asking, "list_graphs", r#"{"path":"hall.fwdoc"}"#)?;
    let revision = read
        .get("document")
        .and_then(|held| held.get("revision")?.write());
    let revision = revision.ok_or("no revision")?;
    let edit = [
        r#"{"path":"hall.fwdoc","revision":"#,
        &revision,
        r#","edits":[{"op":"import","path":"loot.fwdoc","symbol":"#,
        &table.number().to_string(),
        r#"}],"upgrade":true}"#,
    ]
    .concat();
    done(&writer, "edit_document", &edit)?;

    // The structure gains a field where it is declared.
    fields(&mut loot, row, &["wide", "tall"])?;
    save(&scratch, "loot.fwdoc", &loot)?;
    let compiler = open(
        &scratch,
        Permissions::of(&[Permission::Read, Permission::Compile]),
    )?;
    let checked = done(&compiler, "validate", r#"{"path":"hall.fwdoc"}"#)?;
    assert_eq!(checked.get("compiles"), Some(&Json::Bool(true)));
    let compiled = done(&compiler, "compile", "{}")?;
    assert_eq!(compiled.get("compiles"), Some(&Json::Bool(true)));
    Ok(())
}

#[test]
fn a_dialogue_that_names_a_row_of_another_document_is_judged_with_that_table() -> Outcome {
    let scratch = project()?;
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let mut tags = blank(0xD)?;
    let of = commit(&mut tags, &Refactor::CreateStructure)?.symbol;
    let of = of.ok_or("no structure")?;
    let name = "Tag".into();
    commit(&mut tags, &Refactor::Rename { id: of, name })?;
    let id = commit(&mut tags, &Refactor::CreateTable(of))?.symbol;
    let id = id.ok_or("no table")?;
    let row = Row {
        name: "alert".into(),
        value: Literal::Record {
            of,
            fields: Box::default(),
        },
    };
    let what = Box::new(Held::Table(Table {
        of,
        rows: vec![row],
        source: Default::default(),
    }));
    commit(&mut tags, &Refactor::SetContent { id, what })?;
    save(&scratch, "tags.fwdoc", &tags)?;
    let mut talk = blank(0xE)?;
    let id = commit(&mut talk, &Refactor::CreateDialogue)?.symbol;
    let id = id.ok_or("no dialogue")?;
    let beats = vec![Beat::Do {
        act: Act::AddTag("alert".into()),
        then: Then::End,
    }];
    let what = Box::new(Held::Dialogue(Dialogue { beats }));
    commit(&mut talk, &Refactor::SetContent { id, what })?;
    save(&scratch, "talk.fwdoc", &talk)?;

    let compiler = open(
        &scratch,
        Permissions::of(&[Permission::Read, Permission::Compile]),
    )?;
    let checked = done(&compiler, "validate", r#"{"path":"talk.fwdoc"}"#)?;
    assert_eq!(
        checked.get("compiles"),
        Some(&Json::Bool(true)),
        "{checked:?}"
    );
    Ok(())
}

#[test]
fn an_edit_cannot_store_the_number_of_a_row() -> Outcome {
    let scratch = project()?;
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let mut talk = blank(0xE)?;
    let id = commit(&mut talk, &Refactor::CreateDialogue)?.symbol;
    let id = id.ok_or("no dialogue")?;
    let beats = vec![Beat::Do {
        act: Act::AddTag("alert".into()),
        then: Then::End,
    }];
    let what = Box::new(Held::Dialogue(Dialogue { beats }));
    commit(&mut talk, &Refactor::SetContent { id, what })?;
    save(&scratch, "talk.fwdoc", &talk)?;

    let symbol = id.number().to_string();
    let asking = reader(&scratch)?;
    let params = [r#"{"path":"talk.fwdoc","symbol":"#, &symbol, "}"].concat();
    let described = done(&asking, "describe_symbol", &params)?;
    let found = described.get("definition").ok_or("no definition")?;
    let records = found.get("records").and_then(Json::write);
    let records = records.ok_or("no records")?;
    let revision = described
        .get("document")
        .and_then(|held| held.get("revision")?.write());
    let revision = revision.ok_or("no revision")?;
    let numbered = records.replace(r#"\"alert\""#, "5");
    assert_ne!(numbered, records);
    let edit = [
        r#"{"path":"talk.fwdoc","revision":"#,
        &revision,
        r#","edits":[{"op":"set_content","symbol":"#,
        &symbol,
        r#","records":"#,
        &numbered,
        r#"}],"upgrade":true}"#,
    ]
    .concat();
    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    let refused = done(&writer, "edit_document", &edit);
    let refused = refused.err().ok_or("a number was stored")?.to_string();
    assert!(
        refused.contains("by its name, not by a number"),
        "{refused}"
    );
    Ok(())
}
