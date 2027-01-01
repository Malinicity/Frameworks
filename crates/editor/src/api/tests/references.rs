//! A file that a document names and the project does not have: `compile` warns
//! of it as the build of the window does.

use super::super::access::{Permission, Permissions};
use super::{Outcome, open};
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::fs;

#[test]
fn compile_warns_of_a_file_a_table_names_and_the_project_does_not_have() -> Outcome {
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let every = [Permission::Read, Permission::Edit, Permission::Compile];
    let workspace = open(&scratch, Permissions::of(&every))?;
    let done = |verb: &str, params: &str| -> Result<Json, Box<dyn std::error::Error>> {
        let head = r#"{"version":1,"id":"r","verb":""#;
        let request = [head, verb, r#"","params":"#, params, "}"].concat();
        let response = super::super::answer(&workspace, request.as_bytes());
        let written = response.write(workspace.limits().response).text;
        let held = parse_json(&written).ok_or("not JSON")?;
        let result = held.get("receipt").and_then(|held| held.get("result"));
        Ok(result.ok_or(written.clone())?.clone())
    };
    let made = done("create_document", r#"{"path":"views.fwdoc"}"#)?;
    let revision = made.get("document").and_then(|held| held.get("revision"));
    let revision = revision.and_then(Json::write).ok_or("no revision")?;
    // The class is the first declaration, so the column refers to one of it.
    let edits = concat!(
        r#"[{"op":"add_symbol","sort":"class","name":"Card","as":"card"},"#,
        r#"{"op":"add_symbol","sort":"structure","name":"View","as":"view"},"#,
        r#"{"op":"set_signature","symbol":"@view","#,
        r#""inputs":[{"name":"scene","type":"stored=@card"}]},"#,
        r#"{"op":"add_symbol","sort":"table","name":"Views","owner":"@view","as":"views"},"#,
        r#"{"op":"add_row","symbol":"@views","row":"lantern","#,
        r#""values":{"scene":"stored=0 \"\" \"res://gone.tscn\""}}]"#,
    );
    let params = [
        r#"{"path":"views.fwdoc","revision":"#,
        &revision,
        r#","edits":"#,
        edits,
        "}",
    ];
    done("edit_document", &params.concat())?;
    let compiled = done("compile", "{}")?;
    assert_eq!(
        compiled.get("compiles"),
        Some(&Json::Bool(true)),
        "{compiled:?}"
    );
    let Some(Json::List(warnings)) = compiled.get("warnings") else {
        return Err("no warnings".into());
    };
    let told = warnings.iter().find(|held| {
        let message = held.get("message").and_then(Json::text);
        message.is_some_and(|message| message.contains("res://gone.tscn"))
    });
    let told = told.ok_or("the file that is not there is not said")?;
    assert_eq!(
        told.get("code").and_then(Json::text),
        Some("missing_in_project")
    );
    assert!(
        told.get("symbol").and_then(Json::whole).is_some(),
        "{told:?}"
    );
    Ok(())
}
