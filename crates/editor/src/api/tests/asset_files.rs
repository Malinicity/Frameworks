//! `list_unused_assets` and `delete_assets`: what is refused, what goes and what is kept.

use super::super::access::{Permission, Permissions, Toolchain, Workspace};
use super::{Outcome, Scratch, open, project, refused};
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;

fn request(verb: &str, params: &str) -> String {
    let head = r#"{"version":1,"id":"a","verb":""#;
    [head, verb, r#"","params":"#, params, "}"].concat()
}

fn done(workspace: &Workspace, verb: &str, params: &str) -> Result<Json, Box<dyn Error>> {
    let response = super::super::answer(workspace, request(verb, params).as_bytes());
    let written = response.write(workspace.limits().response).text;
    let held = parse_json(&written).ok_or("not JSON")?;
    let result = held.get("receipt").and_then(|held| held.get("result"));
    Ok(result.ok_or(written.clone())?.clone())
}

fn paths(held: &Json, list: &str) -> Vec<String> {
    let rows = held.get(list).map_or(&[][..], Json::list);
    let rows = rows.iter().filter_map(|row| row.get("path")?.text());
    rows.map(str::to_owned).collect()
}

#[test]
fn a_page_says_how_many_files_it_could_not_look_into() -> Outcome {
    let scratch = project()?;
    for name in ["a.png", "b.png"] {
        fs::write(scratch.file(name), "p")?;
        let record = scratch.file(&[name, ".import"].concat());
        fs::write(record, "<<<<<<< HEAD\n[remap]\n")?;
    }
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let reading = open(&scratch, Permissions::of(&[Permission::Read]))?;
    let listed = done(&reading, "list_unused_assets", r#"{"limit":1}"#)?;
    assert_eq!(listed.get("unread").map(|held| held.list().len()), Some(1));
    let total = listed.get("unread_total").and_then(Json::write);
    assert_eq!(total.as_deref(), Some("2"));
    Ok(())
}

/// L-SCN-1: a scene is deleted by the same verb, and whatever names it keeps it.
#[test]
fn a_scene_is_deleted_only_when_nothing_names_it() -> Outcome {
    let scratch = project()?;
    let level = "[gd_scene format=3 uid=\"uid://c1level\"]\n";
    let holder = "[gd_scene format=3]\n[ext_resource path=\"res://part.tscn\" id=\"1\"]\n";
    let spare = "[gd_scene format=3 uid=\"uid://c1spare\"]\n";
    let settings = "config_version=5\n[application]\nrun/main_scene=\"uid://c1level\"\n";
    for (name, text) in [
        ("project.godot", settings),
        ("level.tscn", level),
        ("holder.tscn", holder),
        ("part.tscn", "[gd_scene format=3]\n"),
        ("spare.tscn", spare),
    ] {
        fs::write(scratch.file(name), text)?;
    }
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let state = Scratch::new()?;
    let toolchain = Toolchain {
        state: Some(state.path().to_path_buf()),
        ..Toolchain::default()
    };
    let every = [Permission::Read, Permission::Delete];
    let deleting = open(&scratch, Permissions::of(&every))?.with(toolchain);

    for (scene, namer) in [("level", "project.godot"), ("part", "holder.tscn")] {
        let asked = [r#"{"paths":["res://"#, scene, r#".tscn"],"dry_run":true}"#].concat();
        let held = done(&deleting, "delete_assets", &asked)?;
        let used = held.get("used").ok_or("no used")?.list();
        let by = used.first().ok_or("not used")?;
        assert_eq!(paths(by, "by"), [["res://", namer].concat()]);
    }
    let asked = r#"{"paths":["res://spare.tscn"],"dry_run":true}"#;
    let held = done(&deleting, "delete_assets", asked)?;
    assert_eq!(paths(&held, "used"), [""; 0]);
    let revision = held.get("revision").and_then(Json::write);
    let revision = revision.ok_or("no revision")?;
    let head = r#"{"paths":["res://spare.tscn"],"confirm":true,"revision":"#;
    done(&deleting, "delete_assets", &[head, &revision, "}"].concat())?;
    assert!(!scratch.file("spare.tscn").exists());
    assert!(scratch.file("level.tscn").is_file());
    Ok(())
}

#[test]
fn an_asset_is_deleted_only_when_nothing_names_it() -> Outcome {
    let scratch = project()?;
    let scene = "[gd_scene format=3]\n[ext_resource path=\"res://used.png\" id=\"1\"]\n";
    for (name, text) in [
        ("main.tscn", scene),
        ("used.png", "u"),
        ("loose.png", "l"),
        ("loose.png.import", "[remap]\n"),
    ] {
        fs::write(scratch.file(name), text)?;
    }
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    let state = Scratch::new()?;
    let toolchain = Toolchain {
        state: Some(state.path().to_path_buf()),
        ..Toolchain::default()
    };
    let every = [Permission::Read, Permission::Delete];
    let deleting = open(&scratch, Permissions::of(&every))?.with(toolchain);
    let editing = open(&scratch, Permissions::of(&[Permission::Edit]))?;

    let listed = done(&deleting, "list_unused_assets", "{}")?;
    assert_eq!(
        paths(&listed, "assets"),
        ["res://loose.png", "res://main.tscn"]
    );

    let asked = r#"{"paths":["res://used.png"],"dry_run":true}"#;
    let code = refused(&editing, &request("delete_assets", asked));
    assert_eq!(code.as_deref(), Some("permission_denied"));
    let held = done(&deleting, "delete_assets", asked)?;
    let used = held.get("used").ok_or("no used")?.list();
    let by = used.first().ok_or("not used")?;
    assert_eq!(paths(by, "by"), ["res://main.tscn"]);
    let revision = held.get("revision").and_then(Json::write);
    let revision = revision.ok_or("no revision")?;
    let apply = [
        r#"{"paths":["res://used.png"],"confirm":true,"revision":"#,
        &revision,
        "}",
    ]
    .concat();
    let code = refused(&deleting, &request("delete_assets", &apply));
    assert_eq!(code.as_deref(), Some("in_use"));
    assert!(scratch.file("used.png").is_file());

    let asked = r#"{"paths":["res://loose.png"],"dry_run":true}"#;
    let held = done(&deleting, "delete_assets", asked)?;
    assert_eq!(
        paths(&held, "files"),
        ["res://loose.png", "res://loose.png.import"]
    );
    let revision = held.get("revision").and_then(Json::write);
    let revision = revision.ok_or("no revision")?;
    let head = [r#"{"paths":["res://loose.png"],"revision":"#, &revision].concat();
    let code = refused(&deleting, &request("delete_assets", &[&head, "}"].concat()));
    assert_eq!(code.as_deref(), Some("confirmation_required"));
    let apply = [&head, r#","confirm":true}"#].concat();
    fs::write(scratch.file("loose.png"), "drawn again")?;
    let code = refused(&deleting, &request("delete_assets", &apply));
    assert_eq!(code.as_deref(), Some("stale_revision"));
    fs::write(scratch.file("loose.png"), "l")?;
    let done = done(&deleting, "delete_assets", &apply)?;
    assert_eq!(done.get("written"), Some(&Json::Bool(true)));
    assert!(!scratch.file("loose.png").exists());
    assert!(!scratch.file("loose.png.import").exists());
    assert!(done.get("kept").and_then(Json::text).is_some());

    let gone = r#"{"paths":["res://loose.png"],"dry_run":true}"#;
    let code = refused(&deleting, &request("delete_assets", gone));
    assert_eq!(code.as_deref(), Some("not_found"));
    let theirs = r#"{"paths":["res://addons/kit/a.png"],"dry_run":true}"#;
    let code = refused(&deleting, &request("delete_assets", theirs));
    assert_eq!(code.as_deref(), Some("protected_path"));
    Ok(())
}
