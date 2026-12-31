//! A refusal about game content says which state, or which row and field.

use super::super::access::{Permission, Permissions, Workspace};
use super::{Outcome, open};
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use visual::authoring::Authoring;
use visual::document::{DocumentData, DocumentId, encode};
use visual::graph::{DataType, GraphError, Literal, Session, SymbolId};
use visual::semantic::{
    CellRef, Content, Held, Port, Row, Source, StateTree, Structure, Table, TreeNeed, TreeState,
    TreeTask,
};

/// A project of one document `id` with what `fill` declares, and its workspace.
fn project(
    id: u128,
    fill: impl FnOnce(&mut DocumentData) -> Outcome,
) -> Result<(crate::storage::tests::Scratch, Workspace), Box<dyn Error>> {
    let scratch = crate::storage::tests::Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let session = Session::new(16, 16).map_err(GraphError::message)?;
    let authoring = Authoring::new(DocumentId::new(id), [(Box::from("Main"), session)]);
    let held = authoring.map_err(|error| error.message())?;
    let mut held = held.snapshot().map_err(|error| error.message())?;
    held.next_symbol = 96_900;
    fill(&mut held)?;
    let written = encode(&held).map_err(|error| error.problem.message())?;
    fs::write(scratch.file("held.fwdoc"), written)?;
    let allowed = Permissions::of(&[Permission::Read, Permission::Edit, Permission::Compile]);
    let workspace = open(&scratch, allowed)?;
    Ok((scratch, workspace))
}

/// What `verb` answers with `params`, and whether it ended well.
fn asked(workspace: &Workspace, verb: &str, params: &str) -> Result<(Json, bool), Box<dyn Error>> {
    let request = [
        r#"{"version":1,"id":"1","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat();
    let response = super::super::answer(workspace, request.as_bytes());
    let written = response.write(workspace.limits().response);
    let answered = parse_json(&written.text).ok_or("not JSON")?;
    let receipt = answered
        .get("receipt")
        .ok_or_else(|| written.text.clone())?;
    let result = receipt.get("result").ok_or("no result")?;
    Ok((result.clone(), written.done))
}

#[test]
fn a_row_that_lacks_a_value_is_named_with_its_field() -> Outcome {
    let (_scratch, workspace) = project(0xAB3, |held| {
        let port = |id, name: &str, default| Port {
            id: SymbolId::new(id),
            name: name.into(),
            default,
        };
        held.symbols.structures.push(Structure {
            id: SymbolId::new(96_400),
            name: "Ability".into(),
            version: 0,
            fields: vec![
                port(96_401, "Effect", Literal::Text("".into())),
                port(96_402, "Cost", Literal::Absent(DataType::Integer)),
            ],
            row_links: Vec::new(),
            source: Source::Here,
        });
        let row = |name: &str, fields: Vec<(SymbolId, Literal)>| Row {
            name: name.into(),
            value: Literal::Record {
                of: SymbolId::new(96_400),
                fields: fields.into(),
            },
        };
        held.symbols.contents.push(Content {
            id: SymbolId::new(96_403),
            name: "Abilities".into(),
            what: Held::Table(Table {
                of: SymbolId::new(96_400),
                rows: vec![
                    row("Strike", vec![(SymbolId::new(96_402), Literal::Integer(2))]),
                    row("Dash", Vec::new()),
                ],
                source: Source::Here,
            }),
        });
        Ok(())
    })?;
    let named = "(table Abilities, row Dash, field Cost)";
    let (done, _) = asked(&workspace, "validate", r#"{"path":"held.fwdoc"}"#)?;
    let found = done.get("diagnostics").ok_or("no diagnostics")?.list();
    let at = found
        .iter()
        .find(|held| held.get("code").and_then(Json::text) == Some("FW0026"))
        .ok_or("no finding")?;
    let message = at.get("message").and_then(Json::text).ok_or("no message")?;
    assert!(message.ends_with(named), "{message}");
    let (result, done) = asked(&workspace, "compile", "{}")?;
    assert!(!done);
    let refusals = result.get("refusals").ok_or("no refusals")?.list();
    let at = refusals.first().ok_or("no refusal")?;
    assert_eq!(at.get("code").and_then(Json::text), Some("FW0026"));
    let message = at.get("message").and_then(Json::text).ok_or("no message")?;
    assert!(message.ends_with(named), "{message}");
    let row = at.get("row").ok_or("no row")?;
    assert_eq!(row.get("field").and_then(Json::text), Some("Cost"));
    assert_eq!(row.get("number").and_then(Json::whole), Some(2));
    Ok(())
}

/// The answer to one edit of the tree of `held.fwdoc`, as it is now.
fn edited(workspace: &Workspace, edit: &str) -> Result<(Json, bool), Box<dyn Error>> {
    let (read, _) = asked(workspace, "list_graphs", r#"{"path":"held.fwdoc"}"#)?;
    let document = read.get("document").ok_or("no document")?;
    let revision = document.get("revision").and_then(Json::write);
    let revision = revision.ok_or("no revision")?;
    let params = [
        r#"{"path":"held.fwdoc","upgrade":true,"revision":"#,
        &revision,
        r#","edits":["#,
        edit,
        "]}",
    ]
    .concat();
    asked(workspace, "edit_document", &params)
}

fn records(workspace: &Workspace) -> Result<String, Box<dyn Error>> {
    let params = r#"{"path":"held.fwdoc","symbol":96200}"#;
    let (result, _) = asked(workspace, "describe_symbol", params)?;
    let definition = result.get("definition").ok_or("no definition")?;
    let lines = definition.get("records").ok_or("no records")?.list();
    let lines = lines.iter().filter_map(Json::text);
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

#[test]
fn a_state_and_a_variable_of_a_tree_go_and_the_rest_are_numbered_anew() -> Outcome {
    let (_scratch, workspace) = project(0xAB4, |held| {
        let mut tree = StateTree::new();
        // Named `value` and `value 2`, as the panel names them.
        for _ in 0..2 {
            tree.add_variable("flag").ok_or("no variable")?;
        }
        for (name, parent) in [("Gone", 0), ("Under", 1), ("Kept", 0)] {
            let needs = (name == "Kept").then(|| TreeNeed {
                variable: 1,
                at_least: Default::default(),
            });
            tree.states.push(TreeState {
                name: name.into(),
                parent: Some(parent),
                needs,
                ..TreeState::default()
            });
        }
        tree.number();
        held.symbols.contents.push(Content {
            id: SymbolId::new(96_200),
            name: "Keeper".into(),
            what: Held::StateTree(tree),
        });
        Ok(())
    })?;
    let root = r#"{"op":"remove_state","symbol":96200,"state":"Root"}"#;
    // A refusal has no receipt, so it comes back as the error.
    assert!(edited(&workspace, root).is_err());
    let gone = r#"{"op":"remove_state","symbol":96200,"state":"Gone"}"#;
    assert!(edited(&workspace, gone)?.1);
    let text = records(&workspace)?;
    assert!(!text.contains("Gone") && !text.contains("Under"), "{text}");
    assert!(text.contains(r#"state "Kept" under=0"#), "{text}");
    assert!(text.contains("needs 1 "), "{text}");
    let first = r#"{"op":"remove_tree_variable","symbol":96200,"variable":"value"}"#;
    assert!(edited(&workspace, first)?.1);
    let text = records(&workspace)?;
    assert!(!text.contains(r#""value""#), "{text}");
    assert!(text.contains("needs 0 "), "{text}");
    Ok(())
}

#[test]
fn a_cell_that_names_no_table_is_refused_with_the_name_of_its_state() -> Outcome {
    let (_scratch, workspace) = project(0xAB2, |held| {
        let mut tree = StateTree::new();
        tree.states.push(TreeState {
            name: "Chase".into(),
            parent: Some(0),
            tasks: vec![TreeTask::WaitFor(
                CellRef::of("@Nope.Row.column").ok_or("not a cell")?,
            )],
            ..TreeState::default()
        });
        tree.number();
        held.symbols.contents.push(Content {
            id: SymbolId::new(96_200),
            name: "Keeper".into(),
            what: Held::StateTree(tree),
        });
        Ok(())
    })?;
    let (result, done) = asked(&workspace, "compile", "{}")?;
    assert!(!done);
    let refusals = result.get("refusals").ok_or("no refusals")?.list();
    let at = refusals.first().ok_or("no refusal")?;
    let message = at.get("message").and_then(Json::text).ok_or("no message")?;
    assert!(
        message.ends_with("at state 2 of state tree Keeper, state Chase"),
        "{message}"
    );
    let state = at.get("state").ok_or("no state")?;
    assert_eq!(state.get("tree").and_then(Json::text), Some("Keeper"));
    assert_eq!(state.get("name").and_then(Json::text), Some("Chase"));
    assert_eq!(state.get("number").and_then(Json::whole), Some(2));
    Ok(())
}
