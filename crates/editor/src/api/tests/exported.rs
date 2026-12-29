//! A member of a class shown in Godot, and the names the engine takes, over
//! the machine interface.

use super::catalog::stored;
use super::nodes::{Desk, desk};
use super::{Outcome, open};
use crate::api::access::{Permission, Permissions};
use builder::{Json, parse_json};
use std::error::Error;

/// How the document writes the declaration `symbol`.
fn records(desk: &Desk, symbol: &str) -> Result<String, Box<dyn Error>> {
    let asked = [r#"{"path":"a.fwdoc","symbol":"#, symbol, "}"].concat();
    let held = desk.done("describe_symbol", &asked)?;
    let definition = held.get("definition").ok_or("no definition")?;
    let records = definition.get("records").map_or(&[][..], Json::list);
    let lines: Vec<_> = records.iter().filter_map(Json::text).collect();
    Ok(lines.join("\n"))
}

#[test]
fn a_member_is_shown_in_godot_changed_and_hidden() -> Outcome {
    let desk = desk()?;
    let hidden = records(&desk, "1")?;
    desk.edited(
        r#"{"op":"set_export","symbol":1,"export":{"group":"Stats",
        "hint":{"kind":"range","min":0,"max":9.5,"step":1,"suffix":"hp"}}}"#,
    )?;
    let shown = records(&desk, "1")?;
    for part in ["export", "count", "Stats", "9.5", "hp"] {
        assert!(shown.contains(part), "{part} is not in {shown}");
    }
    // What is not named is kept.
    desk.edited(r#"{"op":"set_export","symbol":1,"export":{"help":"Coins held"}}"#)?;
    let described = records(&desk, "1")?;
    for part in ["Stats", "9.5", "Coins held"] {
        assert!(described.contains(part), "{part} is not in {described}");
    }
    let unfit = r#"{"op":"set_export","symbol":1,"export":{"hint":{"kind":"multiline"}}}"#;
    let refused = desk.edited(unfit).err().map(|why| why.to_string());
    assert!(refused.is_some_and(|why| why.contains("edit_refused")));
    assert_eq!(records(&desk, "1")?, described);
    desk.edited(r#"{"op":"set_export","symbol":1,"export":null}"#)?;
    assert_eq!(records(&desk, "1")?, hidden);
    Ok(())
}

#[test]
fn compile_refuses_a_class_the_engine_has() -> Outcome {
    let desk = desk()?;
    desk.edited(r#"{"op":"add_symbol","sort":"class","name":"RigidBody3D"}"#)?;
    let compiler = open(&desk.scratch, Permissions::of(&[Permission::Compile]))?;
    let compiles = || -> Result<Json, Box<dyn Error>> {
        let asked = br#"{"version":1,"id":"1","verb":"compile","params":{}}"#;
        let response = crate::api::answer(&compiler, asked);
        let written = response.write(compiler.limits().response).text;
        let answer = parse_json(&written).ok_or("not an answer")?;
        let result = answer.get("receipt").and_then(|held| held.get("result"));
        let compiles = result.and_then(|held| held.get("compiles"));
        Ok(compiles.ok_or(written)?.clone())
    };
    // Nothing tells the names of the engine before it was ever asked.
    assert_eq!(compiles()?, Json::Bool(true));
    stored(&desk)?;
    assert_eq!(compiles()?, Json::Bool(false));
    Ok(())
}
