//! The import options of a file are read and a change is shown without the engine.

use super::super::access::{Permission, Permissions, Toolchain};
use super::{Outcome, open, project};
use builder::{Json, parse_json};
use std::fs;

const RECORD: &str = "[remap]\n\nimporter=\"scene\"\n\n[deps]\n\n[params]\n\nanimation/fps=30\ngltf/embedded_image_handling=1\n";

const CACHE: &str = "::res://::1\nhero.glb::PackedScene::1::1::1::1::::<><><>0<>0<>x<>res://.godot/imported/h.scn::uid://a::::res://hero_Skin.png<>uid://b::::res://wood.png\nhero_idle.glb::PackedScene::2::1::1::1::::<><><>0<>0<>x<>res://.godot/imported/i.scn::uid://c::::res://hero_idle_Skin.png\n";

#[test]
fn an_option_the_importer_does_not_have_imports_nothing() -> Outcome {
    let scratch = project()?;
    fs::write(scratch.file("hero.gltf"), r#"{"asset":{"version":"2.0"}}"#)?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let granted = [Permission::Read, Permission::Edit, Permission::Execute];
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        trust: true,
        ..Toolchain::default()
    };
    let workspace = open(&scratch, Permissions::of(&granted))?.with(toolchain);
    let request = r#"{"version":1,"id":"1","verb":"change_import_options","params":{"path":"res://hero.gltf","options":{"no/such":true}}}"#;
    let response = super::super::answer(&workspace, request.as_bytes());
    let answer = response.write(workspace.limits().response).text;
    assert!(answer.contains("no import option no/such"), "{answer}");
    assert!(!scratch.file("hero.gltf.import").exists(), "{answer}");
    Ok(())
}

#[test]
fn the_import_options_of_a_file_are_read_and_a_change_is_shown() -> Outcome {
    let scratch = project()?;
    fs::write(scratch.file("hero.glb"), r#"{"images":[{"name":"Skin"}]}"#)?;
    fs::write(scratch.file("hero.glb.import"), RECORD)?;
    fs::write(scratch.file("hero_Skin.png"), "pixels")?;
    // Another model's picture, whose name starts as this one's does, and a picture this model
    // uses that was not extracted from it.
    fs::write(scratch.file("hero_idle_Skin.png"), "pixels")?;
    fs::write(scratch.file("wood.png"), "pixels")?;
    // What the engine records of its imports.
    let cache = scratch.file(".godot/editor/filesystem_cache10");
    fs::create_dir_all(cache.parent().ok_or("no folder")?)?;
    fs::write(&cache, CACHE)?;
    let workspace = open(
        &scratch,
        Permissions::of(&[Permission::Read, Permission::Edit]),
    )?;
    let ask = |verb: &str, params: &str| {
        let request = [
            r#"{"version":1,"id":"1","verb":""#,
            verb,
            r#"","params":"#,
            params,
            "}",
        ]
        .concat();
        let response = super::super::answer(&workspace, request.as_bytes());
        parse_json(&response.write(workspace.limits().response).text).ok_or("not JSON")
    };
    let held = ask("read_import_options", r#"{"path":"res://hero.glb"}"#)?;
    let held = held
        .get("receipt")
        .and_then(|held| held.get("result"))
        .ok_or("no result")?;
    assert_eq!(held.get("importer").and_then(Json::text), Some("scene"));
    let options = held.get("options").ok_or("no options")?.list();
    assert_eq!(options.len(), 2);
    let extracted = held.get("extracted").ok_or("no pictures")?.list();
    let extracted: Vec<_> = extracted.iter().filter_map(Json::text).collect();
    assert_eq!(extracted, ["res://hero_Skin.png"]);
    let params =
        r#"{"path":"res://hero.glb","options":{"gltf/embedded_image_handling":2},"dry_run":true}"#;
    let shown = ask("change_import_options", params)?;
    let shown = shown
        .get("receipt")
        .and_then(|held| held.get("result"))
        .ok_or("no result")?;
    assert_eq!(shown.get("changed"), Some(&Json::Bool(true)));
    assert_eq!(shown.get("written"), Some(&Json::Bool(false)));
    let options = shown.get("options").ok_or("no options")?.list();
    let handling = options
        .iter()
        .find(|held| held.get("name").and_then(Json::text) == Some("gltf/embedded_image_handling"));
    let value = handling.and_then(|held| held.get("value"));
    assert_eq!(
        value,
        Some(&Json::Number("2".into())),
        "a dry run shows what it would write"
    );
    assert_eq!(fs::read_to_string(scratch.file("hero.glb.import"))?, RECORD);
    Ok(())
}
