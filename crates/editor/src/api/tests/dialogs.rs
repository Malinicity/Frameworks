//! Handwritten modules, project settings, assets and drafts: what each
//! writes, from which revision, and what is only read.

use super::super::access::{Permission, Permissions, Toolchain, Workspace};
use super::{Outcome, open, project, reader, refused};
use crate::storage::{Base, draft};
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph};
use visual::graph::GraphData;

type Made<T> = Result<T, Box<dyn Error>>;

fn request(verb: &str, params: &str) -> String {
    [
        r#"{"version":1,"id":"d","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat()
}

fn done(workspace: &Workspace, verb: &str, params: &str) -> Made<Json> {
    let response = super::super::answer(workspace, request(verb, params).as_bytes());
    let written = response.write(workspace.limits().response).text;
    let held = parse_json(&written).ok_or("not JSON")?;
    let result = held.get("receipt").and_then(|held| held.get("result"));
    Ok(result.ok_or(written.clone())?.clone())
}

fn revision(held: &Json) -> Made<String> {
    let held = held.get("revision").and_then(Json::write);
    Ok(held.ok_or("no revision")?)
}

#[test]
fn a_module_is_written_only_in_its_folder_and_from_its_revision() -> Outcome {
    let scratch = project()?;
    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    for path in [
        "score.rs",
        "rust_modules/../score.rs",
        "frameworks_generated/a.rs",
        "rust_modules/.kept/a.rs",
        "rust_modules/a.gd",
        "addons/rust_modules/a.rs",
    ] {
        let params = [r#"{"path":""#, path, r#"","text":"x"}"#].concat();
        let code = refused(&writer, &request("write_source", &params));
        assert_eq!(code.as_deref(), Some("protected_path"), "{path}");
    }
    let new = r#"{"path":"rust_modules/score/mod.rs","text":"pub struct Score;\n"}"#;
    let code = refused(&reader(&scratch)?, &request("write_source", new));
    assert_eq!(code.as_deref(), Some("permission_denied"));
    let first = revision(&done(&writer, "write_source", new)?)?;
    let code = refused(&writer, &request("write_source", new));
    assert_eq!(code.as_deref(), Some("already_exists"));
    let next = [
        r#"{"path":"rust_modules/score/mod.rs","text":"pub struct Other;\n","revision":"#,
        &first,
    ]
    .concat();
    let unsaid = [&next, "}"].concat();
    let code = refused(&writer, &request("write_source", &unsaid));
    assert_eq!(code.as_deref(), Some("confirmation_required"));
    let said = [&next, r#","confirm":true}"#].concat();
    done(&writer, "write_source", &said)?;
    let code = refused(&writer, &request("write_source", &said));
    assert_eq!(code.as_deref(), Some("stale_revision"));

    let asking = reader(&scratch)?;
    let held = done(&asking, "read_source", "{}")?;
    let held = held.get("modules").ok_or("no modules")?.list();
    assert_eq!(held.len(), 1);
    let one = done(
        &asking,
        "read_source",
        r#"{"path":"rust_modules/score/mod.rs"}"#,
    )?;
    let text = one.get("text").and_then(Json::text);
    assert_eq!(text, Some("pub struct Other;\n"));
    // Generated source takes Compile besides.
    let code = refused(
        &asking,
        &request("read_source", r#"{"path":"rules/door.fwdoc"}"#),
    );
    assert_eq!(code.as_deref(), Some("permission_denied"));
    Ok(())
}

#[test]
fn settings_change_from_their_revision_and_assets_are_listed() -> Outcome {
    let scratch = project()?;
    fs::write(
        scratch.file("main.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Node\"]\n",
    )?;
    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    let asking = reader(&scratch)?;
    let held = done(&asking, "read_settings", "{}")?;
    assert_eq!(held.get("main_scene"), Some(&Json::Null));
    let first = revision(&held)?;
    let params = |rest: &str| [r#"{"revision":"#, &first, rest, "}"].concat();
    let unknown = params(r#","main_scene":"res://none.tscn""#);
    let code = refused(&writer, &request("change_settings", &unknown));
    assert_eq!(code.as_deref(), Some("edit_refused"));
    let asked = params(r#","name":"Hall","main_scene":"res://main.tscn""#);
    done(&writer, "change_settings", &asked)?;
    let code = refused(&writer, &request("change_settings", &asked));
    assert_eq!(code.as_deref(), Some("stale_revision"));
    let now = done(&asking, "read_settings", "{}")?;
    assert_eq!(now.get("name").and_then(Json::text), Some("Hall"));
    let scene = now.get("main_scene").and_then(Json::text);
    assert_eq!(scene, Some("res://main.tscn"));

    let listed = done(&asking, "list_assets", "{}")?;
    let assets = listed.get("assets").ok_or("no assets")?.list();
    let mut paths = assets.iter().filter_map(|held| held.get("path")?.text());
    assert!(paths.any(|path| path == "res://main.tscn"));
    Ok(())
}

#[test]
fn a_draft_is_read_where_it_is_and_only_of_this_project() -> Outcome {
    let scratch = project()?;
    let folder = scratch.file("state").join("recovery");
    fs::create_dir_all(&folder)?;
    let graph = NamedGraph {
        id: GraphId::new(0),
        name: "Unsaved".into(),
        data: GraphData::default(),
    };
    let document = DocumentData::new(DocumentId::new(0xABC), vec![graph]);
    let origin = draft::Origin {
        path: scratch.file("rules").join("door.fwdoc"),
        base: Base::of(b"held"),
    };
    let elsewhere = draft::Origin {
        path: scratch.file("state").join("..").join("..").join("a.fwdoc"),
        base: Base::of(b"held"),
    };
    for (session, origin) in [(1, origin), (2, elsewhere)] {
        let file = folder.join(draft::file_name(7, document.id, session));
        let held = draft::Draft {
            origin: Some(origin),
            document: document.clone(),
        };
        draft::write(&file, &held).map_err(|error| error.message())?;
    }
    let toolchain = Toolchain {
        state: Some(scratch.file("state")),
        ..Toolchain::default()
    };
    let asking = reader(&scratch)?.with(toolchain);
    let held = done(&asking, "read_drafts", "{}")?;
    let drafts = held.get("drafts").ok_or("no drafts")?.list();
    assert_eq!(drafts.len(), 1);
    let one = drafts.first().ok_or("no draft")?;
    let path = one.get("path").and_then(Json::text);
    assert_eq!(path, Some("rules/door.fwdoc"));
    let text = one.get("text").and_then(Json::text).ok_or("no text")?;
    assert!(text.contains("Unsaved"));
    assert_eq!(fs::read_dir(&folder)?.count(), 2);
    Ok(())
}
