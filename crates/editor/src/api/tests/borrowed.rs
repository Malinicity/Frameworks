//! A table and a structure of another document, over the machine interface.

use super::{Outcome, Permission, Permissions, open, project, reader};
use crate::api::access::Workspace;
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use visual::authoring::{Authoring, PortDraft, Refactor};
use visual::document::{DocumentId, encode};
use visual::graph::{AbilityEvent, AbilityNode, DataType, Float, Kind, Literal, Pin, Position};
use visual::graph::{Edit, Endpoint, Service, Session, SymbolId};
use visual::semantic::{Act, Beat, Dialogue, Held, Row, Scope, Table, Then};

mod removed;
mod tables;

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

/// A table of `fields` under the structure `name`, with one row that says `said`.
fn rules(
    held: &mut Authoring,
    name: &str,
    fields: &[(&str, Literal)],
    (row, said): (&str, &[(&str, &str)]),
) -> Made<SymbolId> {
    let of = commit(held, &Refactor::CreateStructure)?.symbol;
    let of = of.ok_or("no structure")?;
    let renamed = name.into();
    commit(
        held,
        &Refactor::Rename {
            id: of,
            name: renamed,
        },
    )?;
    let port = |(name, default): &(&str, Literal)| PortDraft {
        id: None,
        name: String::from(*name),
        default: default.clone(),
    };
    let drafts = fields.iter().map(port).collect();
    commit(
        held,
        &Refactor::SetFields {
            id: of,
            fields: drafts,
        },
    )?;
    let declared = held.symbols().structure(of).ok_or("no structure")?;
    let mut values = Vec::new();
    for (field, value) in said {
        let found = declared.fields.iter().find(|held| *held.name == **field);
        let found = found.ok_or("no field")?;
        values.push((found.id, Literal::Text((*value).into())));
    }
    values.sort_by_key(|(id, _)| *id);
    let table = commit(held, &Refactor::CreateTable(of))?.symbol;
    let table = table.ok_or("no table")?;
    let value = Literal::Record {
        of,
        fields: values.into(),
    };
    let what = Box::new(Held::Table(Table {
        of,
        rows: vec![Row {
            name: row.into(),
            value,
        }],
        source: Default::default(),
    }));
    commit(held, &Refactor::SetContent { id: table, what })?;
    Ok(table)
}

/// The class `Slash`, a graph of an ability that plays a cue a table declares.
fn slash() -> Made<Authoring> {
    let mut held = blank(0xF)?;
    let class = commit(&mut held, &Refactor::CreateClass)?.symbol;
    let class = class.ok_or("no class")?;
    let name = "Slash".into();
    commit(&mut held, &Refactor::Rename { id: class, name })?;
    commit(
        &mut held,
        &Refactor::SetAbility {
            class,
            ability: true,
        },
    )?;
    let made = commit(&mut held, &Refactor::CreateFunction)?;
    let (id, graph) = (made.symbol, made.graph.ok_or("no graph")?);
    let owner = Some(class);
    let id = id.ok_or("no function")?;
    commit(&mut held, &Refactor::SetOwner { id, owner })?;
    let mut place = |kind, at| {
        let placed = held.place(graph, kind, Position::new(at, 0));
        placed.map_err(|error| error.message())?.ok_or("not placed")
    };
    let on = Kind::Service(
        Service::Ability(AbilityNode::On(AbilityEvent::Activated)),
        None,
    );
    let started = place(on, 300)?;
    let cue = place(Kind::Service(Service::Ability(AbilityNode::Cue), None), 600)?;
    let named = place(Kind::Literal(DataType::Text), 450)?;
    let link = |from, out, to, into| {
        Edit::Connect(
            Endpoint {
                node: from,
                pin: out,
            },
            Endpoint {
                node: to,
                pin: into,
            },
        )
    };
    for edit in [
        Edit::Literal(named, Literal::Text("Cue.Slash".into())),
        link(started, Pin::Next, cue, Pin::Enter),
        link(named, Pin::Value, cue, Pin::Slot(0)),
    ] {
        let revision = held.session(graph).ok_or("no graph")?.revision();
        let applied = held.edit(graph).apply(revision, edit);
        applied.map_err(|error| error.message())?;
    }
    Ok(held)
}

/// The rules of a game whose ability `Slash` runs the graph `graph`.
fn content(graph: &str) -> Made<(Authoring, SymbolId)> {
    let text = || Literal::Text(Box::default());
    let amount = || Literal::Float(Float::default());
    let mut held = blank(0xC)?;
    let tags = [("Note", text())];
    let tag = rules(&mut held, "Tag", &tags, ("Cue.Slash", &[]))?;
    let columns = [
        ("Graph", text()),
        ("Effect", text()),
        ("Cue", text()),
        ("Target", Literal::Integer(0)),
        ("Cost", text()),
        ("CostAmount", amount()),
        ("Cooldown", amount()),
        ("CooldownTag", text()),
    ];
    let said = [("Graph", graph)];
    rules(&mut held, "Ability", &columns, ("Slash", &said))?;
    Ok((held, tag))
}

#[test]
fn an_ability_graph_and_the_table_that_names_it_are_judged_together() -> Outcome {
    let scratch = project()?;
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    save(&scratch, "content.fwdoc", &content("Slash")?.0)?;
    save(&scratch, "slash.fwdoc", &slash()?)?;
    let asking = open(
        &scratch,
        Permissions::of(&[Permission::Read, Permission::Compile]),
    )?;
    for path in ["content.fwdoc", "slash.fwdoc"] {
        let params = [r#"{"path":""#, path, r#""}"#].concat();
        let checked = done(&asking, "validate", &params)?;
        let compiles = checked.get("compiles");
        assert_eq!(compiles, Some(&Json::Bool(true)), "{path}: {checked:?}");
    }
    Ok(())
}

#[test]
fn a_document_that_does_not_compile_for_another_says_why() -> Outcome {
    let scratch = project()?;
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let (rules, tag) = content("Gone")?;
    save(&scratch, "content.fwdoc", &rules)?;
    save(&scratch, "hall.fwdoc", &blank(0xA)?)?;
    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    let asking = reader(&scratch)?;
    let read = done(&asking, "list_graphs", r#"{"path":"hall.fwdoc"}"#)?;
    let revision = read
        .get("document")
        .and_then(|held| held.get("revision")?.write());
    let edit = [
        r#"{"path":"hall.fwdoc","revision":"#,
        &revision.ok_or("no revision")?,
        r#","edits":[{"op":"import","path":"content.fwdoc","symbol":"#,
        &tag.number().to_string(),
        r#"}],"upgrade":true}"#,
    ]
    .concat();
    done(&writer, "edit_document", &edit)?;

    let checked = done(&asking, "validate", r#"{"path":"hall.fwdoc"}"#)?;
    assert_eq!(checked.get("compiles"), Some(&Json::Bool(false)));
    let diagnostics = checked.get("diagnostics").and_then(Json::write);
    let diagnostics = diagnostics.ok_or("no diagnostics")?;
    assert!(diagnostics.contains("FC0038"), "{checked:?}");
    Ok(())
}

/// Changes `hall.fwdoc` by `edits` and answers the diagnostics of the receipt.
fn edited(scratch: &Scratch, edits: &str) -> Made<String> {
    let asking = reader(scratch)?;
    let read = done(&asking, "list_graphs", r#"{"path":"hall.fwdoc"}"#)?;
    let revision = read
        .get("document")
        .and_then(|held| held.get("revision")?.write());
    let asked = [
        r#"{"path":"hall.fwdoc","revision":"#,
        &revision.ok_or("no revision")?,
        r#","edits":["#,
        edits,
        r#"],"upgrade":true,"confirm":true}"#,
    ]
    .concat();
    let writer = open(scratch, Permissions::of(&[Permission::Edit]))?;
    let receipt = done(&writer, "edit_document", &asked)?;
    let found = receipt.get("diagnostics").and_then(Json::write);
    Ok(found.ok_or("no diagnostics")?)
}

#[test]
fn a_member_left_out_of_an_import_is_said_by_name() -> Outcome {
    let scratch = project()?;
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let mut other = blank(0xD)?;
    let kind = commit(&mut other, &Refactor::CreateEnumeration)?.symbol;
    let kind = kind.ok_or("no enumeration")?;
    let class = commit(&mut other, &Refactor::CreateClass)?.symbol;
    let class = class.ok_or("no class")?;
    let scope = Scope::Class(class);
    let ty = DataType::Enum(kind);
    let held = commit(&mut other, &Refactor::CreateVariable { scope, ty })?.symbol;
    let id = held.ok_or("no variable")?;
    let name = "mood".into();
    commit(&mut other, &Refactor::RenameVariable { id, name })?;
    save(&scratch, "other.fwdoc", &other)?;
    save(&scratch, "hall.fwdoc", &blank(0xA)?)?;

    let number = class.number().to_string();
    let import = [
        r#"{"op":"import","path":"other.fwdoc","symbol":"#,
        &number,
        "}",
    ]
    .concat();
    edited(&scratch, &import)?;
    let data = crate::api::project::read_document(&reader(&scratch)?, "hall.fwdoc");
    let (_, data) = data.map_err(|_| "not read")?;
    let taken = data.symbols.imports.first().ok_or("no import")?;
    let taken = taken.id.number().to_string();
    let update = [r#"{"op":"update_import","symbol":"#, &taken, "}"].concat();
    let found = edited(&scratch, &update)?;
    assert!(found.contains("FW0054"), "{found}");
    assert!(found.contains("Left out: mood."), "{found}");
    Ok(())
}
