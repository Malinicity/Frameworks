//! The import options of a file are read and a change is shown without the engine.

use super::super::access::{Permission, Permissions, Toolchain};
use super::{Outcome, open, project};
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::fs;

const RECORD: &str = "[remap]\n\nimporter=\"scene\"\n\n[deps]\n\n[params]\n\nanimation/fps=30\ngltf/embedded_image_handling=1\n";

const CACHE: &str = "::res://::1\nhero.glb::PackedScene::1::1::1::1::::<><><>0<>0<>x<>res://.godot/imported/h.scn::uid://a::::res://hero_Skin.png<>uid://b::::res://wood.png\nhero_idle.glb::PackedScene::2::1::1::1::::<><><>0<>0<>x<>res://.godot/imported/i.scn::uid://c::::res://hero_idle_Skin.png\n";

/// A sound of a tenth of a second: 16 bits, one channel, 8000 samples a second.
fn wav() -> Vec<u8> {
    let data = [0_u8; 1600];
    let mut held = Vec::new();
    held.extend(b"RIFF");
    held.extend((36 + data.len() as u32).to_le_bytes());
    held.extend(b"WAVEfmt ");
    held.extend(16_u32.to_le_bytes());
    held.extend([1_u16, 1].map(u16::to_le_bytes).concat());
    held.extend([8000_u32, 16000].map(u32::to_le_bytes).concat());
    held.extend([2_u16, 16].map(u16::to_le_bytes).concat());
    held.extend(b"data");
    held.extend((data.len() as u32).to_le_bytes());
    held.extend(data);
    held
}

fn asked(workspace: &super::super::access::Workspace, params: &[&str]) -> String {
    let request = [
        r#"{"version":1,"id":"1","verb":"import_file","params":{"#,
        &params.concat(),
        "}}",
    ]
    .concat();
    let response = super::super::answer(workspace, request.as_bytes());
    response.write(workspace.limits().response).text
}

/// `"source":…,"path":…` of a file of `folder`, as a request writes them.
fn from(folder: &Scratch, name: &str, path: &str) -> String {
    let source = folder.file(name).to_string_lossy().replace('\\', "\\\\");
    [r#""source":""#, &source, r#"","path":""#, path, "\""].concat()
}

#[test]
fn a_file_from_outside_is_shown_before_anything_is_written() -> Outcome {
    let scratch = project()?;
    let away = Scratch::new()?;
    fs::write(away.file("hit.wav"), wav())?;
    fs::write(scratch.file("held.wav"), "old")?;
    let granted = [Permission::Edit, Permission::Execute];
    // An engine that is named and never started: nothing gets that far.
    let toolchain = Toolchain {
        godot: Some(std::env::current_exe()?),
        ..Toolchain::default()
    };
    let workspace = open(&scratch, Permissions::of(&granted))?.with(toolchain);

    let new = from(&away, "hit.wav", "res://audio/hit.wav");
    let shown = asked(&workspace, &[&new, r#","dry_run":true"#]);
    assert!(shown.contains(r#""replaced":false"#), "{shown}");
    assert!(shown.contains(r#""written":false"#), "{shown}");
    assert!(shown.contains(r#""bytes":1644"#), "{shown}");
    assert!(!scratch.file("audio").exists(), "{shown}");

    // A file that is there tells its revision, which replacing it takes.
    let over = from(&away, "hit.wav", "res://held.wav");
    let shown = asked(&workspace, &[&over, r#","dry_run":true"#]);
    assert!(shown.contains(r#""replaced":true"#), "{shown}");
    let there = asked(&workspace, &[&over]);
    assert!(there.contains("already_exists"), "{there}");
    let other = r#","revision":{"length":3,"hash":"0000000000000000"},"confirm":true"#;
    let stale = asked(&workspace, &[&over, other]);
    assert!(stale.contains("stale_revision"), "{stale}");
    let replaces = parse_json(&shown).ok_or("not JSON")?;
    let replaces = replaces.get("receipt").and_then(|held| held.get("result"));
    let revision = replaces.and_then(|held| held.get("replaces"));
    let revision = revision.and_then(Json::write).ok_or("no revision")?;
    let unconfirmed = asked(&workspace, &[&over, r#","revision":"#, &revision]);
    assert!(
        unconfirmed.contains("confirmation_required"),
        "{unconfirmed}"
    );

    // Nothing is imported in a project that is not trusted.
    let untrusted = asked(&workspace, &[&new]);
    assert!(untrusted.contains("untrusted_project"), "{untrusted}");
    assert!(!scratch.file("audio").exists());
    assert_eq!(fs::read(scratch.file("held.wav"))?, b"old");

    let outside = from(&away, "hit.wav", "res://../hit.wav");
    let refused = asked(&workspace, &[&outside]);
    assert!(refused.contains("outside_project"), "{refused}");
    let another = from(&away, "hit.wav", "res://hit.ogg");
    let refused = asked(&workspace, &[&another, r#","dry_run":true"#]);
    assert!(refused.contains("edit_refused"), "{refused}");
    Ok(())
}

#[test]
fn a_sound_from_outside_is_imported_and_a_broken_one_leaves_nothing() -> Outcome {
    let scratch = project()?;
    let away = Scratch::new()?;
    fs::write(away.file("hit.wav"), wav())?;
    // The mark of a picture with nothing of one after it.
    fs::write(away.file("broken.png"), b"\x89PNG\r\n\x1a\nnot a picture")?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let granted = [Permission::Read, Permission::Edit, Permission::Execute];
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        trust: true,
        ..Toolchain::default()
    };
    let workspace = open(&scratch, Permissions::of(&granted))?.with(toolchain);

    let done = asked(
        &workspace,
        &[&from(&away, "hit.wav", "res://audio/hit.wav")],
    );
    assert!(done.contains(r#""importer":"wav""#), "{done}");
    assert!(done.contains(r#""written":true"#), "{done}");
    assert_eq!(fs::read(scratch.file("audio/hit.wav"))?, wav());
    assert!(scratch.file("audio/hit.wav.import").is_file());

    let broken = from(&away, "broken.png", "res://audio/broken.png");
    let failed = asked(&workspace, &[&broken]);
    assert!(failed.contains("could not import"), "{failed}");
    assert!(!scratch.file("audio/broken.png").exists(), "{failed}");
    assert!(
        !scratch.file("audio/broken.png.import").exists(),
        "{failed}"
    );
    assert_eq!(fs::read(scratch.file("audio/hit.wav"))?, wav());
    Ok(())
}

#[test]
fn a_video_is_brought_in_and_answers_no_importer() -> Outcome {
    let scratch = project()?;
    let away = Scratch::new()?;
    let video = b"OggS page \x80theora header";
    fs::write(away.file("clip.ogv"), video)?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let granted = [Permission::Read, Permission::Edit, Permission::Execute];
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        trust: true,
        ..Toolchain::default()
    };
    let workspace = open(&scratch, Permissions::of(&granted))?.with(toolchain);

    let done = asked(
        &workspace,
        &[&from(&away, "clip.ogv", "res://video/clip.ogv")],
    );
    assert!(done.contains(r#""importer":null"#), "{done}");
    assert!(done.contains(r#""written":true"#), "{done}");
    assert_eq!(fs::read(scratch.file("video/clip.ogv"))?, video);
    assert!(!scratch.file("video/clip.ogv.import").exists(), "{done}");
    let request = br#"{"version":1,"id":"2","verb":"list_assets","params":{}}"#;
    let response = super::super::answer(&workspace, request);
    let listed = response.write(workspace.limits().response).text;
    let entry = r#""path":"res://video/clip.ogv","uid":"","class":"VideoStreamTheora""#;
    assert!(listed.contains(entry), "{listed}");
    Ok(())
}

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
