//! L-UI-2: the display settings of `project.godot` through `change_settings`.

use super::super::access::{Permission, Permissions};
use super::{Outcome, open, project, refused};
use builder::{Json, parse_json};
use std::fs;

fn request(verb: &str, params: &str) -> String {
    let head = r#"{"version":1,"id":"a","verb":""#;
    [head, verb, r#"","params":"#, params, "}"].concat()
}

#[test]
fn display_settings_are_changed_read_again_and_bounded() -> Outcome {
    let scratch = project()?;
    let every = [Permission::Read, Permission::Edit];
    let editing = open(&scratch, Permissions::of(&every))?;
    let done = |verb: &str, params: &str| -> Result<Json, Box<dyn std::error::Error>> {
        let response = super::super::answer(&editing, request(verb, params).as_bytes());
        let written = response.write(editing.limits().response).text;
        let held = parse_json(&written).ok_or("not JSON")?;
        let result = held.get("receipt").and_then(|held| held.get("result"));
        Ok(result.ok_or(written.clone())?.clone())
    };
    let read = done("read_settings", "{}")?;
    let revision = read
        .get("revision")
        .and_then(Json::write)
        .ok_or("revision")?;
    let head = [r#"{"revision":"#, &revision, r#","display":"#].concat();
    for wrong in [
        r#"{"window/stretch/mode":"wide"}"#,
        r#"{"window/size/viewport_width":0}"#,
        r#"{"window/size/nothing":1}"#,
    ] {
        let asked = [&head, wrong, "}"].concat();
        let code = refused(&editing, &request("change_settings", &asked));
        assert_eq!(code.as_deref(), Some("edit_refused"), "{wrong}");
    }
    let asked = [
        &head,
        r#"{"window/size/viewport_width":1920,"window/size/viewport_height":1080,
            "window/stretch/mode":"canvas_items","window/stretch/aspect":"expand"}}"#,
    ]
    .concat();
    done("change_settings", &asked)?;
    let text = fs::read_to_string(scratch.file("project.godot"))?;
    assert!(text.contains("window/size/viewport_width=1920\n"), "{text}");
    assert!(
        text.contains("window/stretch/mode=\"canvas_items\"\n"),
        "{text}"
    );

    let read = done("read_settings", "{}")?;
    let held = read.get("display").ok_or("no display")?;
    let aspect = held.get("window/stretch/aspect").and_then(Json::text);
    assert_eq!(aspect, Some("expand"));
    let width = held.get("window/size/viewport_width").and_then(Json::write);
    assert_eq!(width.as_deref(), Some("1920"));

    let revision = read
        .get("revision")
        .and_then(Json::write)
        .ok_or("revision")?;
    let asked = [
        r#"{"revision":"#,
        &revision,
        r#","display":{"window/stretch/aspect":null}}"#,
    ]
    .concat();
    done("change_settings", &asked)?;
    let text = fs::read_to_string(scratch.file("project.godot"))?;
    assert!(!text.contains("window/stretch/aspect"), "{text}");
    Ok(())
}
