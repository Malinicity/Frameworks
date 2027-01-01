//! The icon and the boot image of `project.godot` through `change_settings`.

use super::super::access::{Permission, Permissions};
use super::{Outcome, open, project, refused};
use builder::{Json, parse_json};
use std::fs;

fn request(verb: &str, params: &str) -> String {
    let head = r#"{"version":1,"id":"i","verb":""#;
    [head, verb, r#"","params":"#, params, "}"].concat()
}

#[test]
fn the_icon_and_the_boot_image_are_files_of_the_project_or_the_engine_own() -> Outcome {
    let scratch = project()?;
    fs::write(scratch.file("mark.webp"), b"RIFF")?;
    fs::write(scratch.file("start.png"), b"\x89PNG")?;
    let every = [Permission::Read, Permission::Edit];
    let editing = open(&scratch, Permissions::of(&every))?;
    let done = |verb: &str, params: &str| -> Result<Json, Box<dyn std::error::Error>> {
        let response = super::super::answer(&editing, request(verb, params).as_bytes());
        let written = response.write(editing.limits().response).text;
        let held = parse_json(&written).ok_or("not JSON")?;
        let result = held.get("receipt").and_then(|held| held.get("result"));
        Ok(result.ok_or(written.clone())?.clone())
    };
    let revision = |read: &Json| read.get("revision").and_then(Json::write);
    let read = done("read_settings", "{}")?;
    assert_eq!(read.get("application"), Some(&Json::Object(Vec::new())));
    let first = revision(&read).ok_or("revision")?;
    let head = [r#"{"revision":"#, &first, r#","application":"#].concat();
    for wrong in [
        r#"{"config/icon":"res://gone.png"}"#,
        r#"{"config/icon":"res://../mark.webp"}"#,
        r#"{"config/icon":"mark.webp"}"#,
        r#"{"config/icon":7}"#,
        r#"{"boot_splash/image":"res://mark.webp"}"#,
        r#"{"config/name":"res://start.png"}"#,
    ] {
        let asked = [&head, wrong, "}"].concat();
        let code = refused(&editing, &request("change_settings", &asked));
        assert_eq!(code.as_deref(), Some("edit_refused"), "{wrong}");
    }
    let both = r#"{"config/icon":"res://mark.webp","boot_splash/image":"res://start.png"}}"#;
    done("change_settings", &[&head, both].concat())?;
    let text = fs::read_to_string(scratch.file("project.godot"))?;
    assert!(text.contains("config/icon=\"res://mark.webp\"\n"), "{text}");
    assert!(
        text.contains("boot_splash/image=\"res://start.png\"\n"),
        "{text}"
    );

    let read = done("read_settings", "{}")?;
    let held = read.get("application").ok_or("no application")?;
    let icon = held.get("config/icon").and_then(Json::text);
    assert_eq!(icon, Some("res://mark.webp"));
    let second = revision(&read).ok_or("revision")?;
    let none = [
        r#"{"revision":"#,
        &second,
        r#","application":{"config/icon":null}}"#,
    ]
    .concat();
    done("change_settings", &none)?;
    let text = fs::read_to_string(scratch.file("project.godot"))?;
    assert!(!text.contains("config/icon"), "{text}");
    assert!(text.contains("boot_splash/image="), "{text}");
    Ok(())
}
