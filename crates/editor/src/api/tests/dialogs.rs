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

/// A run keeps `project.godot` open so that nothing writes it until the game stops.
#[cfg(windows)]
#[test]
fn a_settings_file_a_run_holds_says_what_to_do() -> Outcome {
    use std::os::windows::fs::OpenOptionsExt as _;
    const SHARE_READ: u32 = 1;
    let scratch = project()?;
    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    let first = revision(&done(&reader(&scratch)?, "read_settings", "{}")?)?;
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(scratch.file("project.godot"))?;
    let asked = [r#"{"revision":"#, &first, r#","name":"Hall"}"#].concat();
    let asked = request("change_settings", &asked);
    let response = super::super::answer(&writer, asked.as_bytes());
    let written = response.write(writer.limits().response).text;
    drop(held);
    assert!(
        written.contains("Stop the game if it is running"),
        "{written}"
    );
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

const MAP: &str = "config_version=5\n\n[input]\n\nmove={\n\"deadzone\": 0.5,\n\"events\": [Object(InputEventScreenTouch,\"index\":0)\n, Object(InputEventJoypadButton,\"device\":-1,\"button_index\":0,\"script\":null)\n]\n}\n";

#[test]
fn input_actions_are_read_and_changed_from_their_revision() -> Outcome {
    let scratch = project()?;
    let settings = scratch.file("project.godot");
    fs::write(&settings, MAP)?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        state: Some(scratch.file("state")),
        ..Toolchain::default()
    };
    let editing = [Permission::Edit];
    let editor = open(&scratch, Permissions::of(&editing))?.with(toolchain.clone());
    let both = Permissions::of(&[Permission::Edit, Permission::Execute]);
    let runner = open(&scratch, both)?.with(toolchain);

    let held = done(&reader(&scratch)?, "read_settings", "{}")?;
    let actions = held.get("actions").ok_or("no actions")?.list();
    let read = actions.first().ok_or("no action")?;
    assert_eq!(read.get("name").and_then(Json::text), Some("move"));
    let events = read.get("events").ok_or("no events")?.list();
    let kinds: Vec<_> = events
        .iter()
        .filter_map(|held| held.get("type")?.text())
        .collect();
    assert_eq!(kinds, ["other", "joy_button"]);
    let first = revision(&held)?;
    let asked = |revision: &str, actions: &str| {
        [r#"{"revision":"#, revision, r#","actions":"#, actions, "}"].concat()
    };

    // What the engine is not needed for takes no permission to run it.
    let zone = asked(&first, r#"[{"name":"move","deadzone":0.3}]"#);
    done(&editor, "change_settings", &zone)?;
    assert_eq!(
        fs::read_to_string(&settings)?,
        MAP.replacen("0.5", "0.3", 1)
    );
    let code = refused(&editor, &request("change_settings", &zone));
    assert_eq!(code.as_deref(), Some("stale_revision"));

    let now = revision(&done(&reader(&scratch)?, "read_settings", "{}")?)?;
    let jump = r#"[{"name":"jump","events":[{"type":"key","key":"Space"}]}]"#;
    let jump = asked(&now, jump);
    let code = refused(&editor, &request("change_settings", &jump));
    assert_eq!(code.as_deref(), Some("permission_denied"));
    done(&runner, "change_settings", &jump)?;
    let written = fs::read_to_string(&settings)?;
    assert!(written.contains("jump={\n\"deadzone\": 0.2,"), "{written}");
    assert!(written.contains("\"physical_keycode\":32"), "{written}");

    let now = revision(&done(&reader(&scratch)?, "read_settings", "{}")?)?;
    for (change, code) in [
        (r#"[{"name":"a/b"}]"#, "edit_refused"),
        (r#"[{"name":"jump","deadzone":2}]"#, "edit_refused"),
        (r#"[{"name":"none","remove":true}]"#, "malformed_request"),
        (
            r#"[{"name":"jump","events":[{"type":"key","key":"Nope"}]}]"#,
            "malformed_request",
        ),
    ] {
        let code_said = refused(&runner, &request("change_settings", &asked(&now, change)));
        assert_eq!(code_said.as_deref(), Some(code), "{change}");
    }
    // An event of a kind the interface does not know is kept where it is asked.
    let kept =
        r#"[{"name":"move","events":[{"type":"other","index":0}]},{"name":"jump","remove":true}]"#;
    done(&runner, "change_settings", &asked(&now, kept))?;
    let written = fs::read_to_string(&settings)?;
    assert!(written.contains("\"events\": [Object(InputEventScreenTouch,\"index\":0)\n]"));
    assert!(!written.contains("InputEventJoypadButton") && !written.contains("jump="));
    Ok(())
}

#[test]
fn the_capacities_of_the_world_are_changed_and_read() -> Outcome {
    let scratch = project()?;
    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    let asking = reader(&scratch)?;
    let first = revision(&done(&asking, "read_settings", "{}")?)?;
    let params = |rest: &str| [r#"{"revision":"#, &first, rest, "}"].concat();
    let over = params(r#","limits":{"entities":0}"#);
    let code = refused(&writer, &request("change_settings", &over));
    assert_eq!(code.as_deref(), Some("edit_refused"));
    let asked = params(r#","limits":{"entities":512}"#);
    done(&writer, "change_settings", &asked)?;
    let now = done(&asking, "read_settings", "{}")?;
    let chosen = now.get("limits").and_then(|held| held.get("entities"));
    assert_eq!(chosen, Some(&Json::Number("512".into())));
    Ok(())
}

#[test]
fn the_layers_are_named_read_and_unnamed() -> Outcome {
    let scratch = project()?;
    let writer = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    let asking = reader(&scratch)?;
    let first = revision(&done(&asking, "read_settings", "{}")?)?;
    let params = |at: &str, rest: &str| [r#"{"revision":"#, at, rest, "}"].concat();
    for wrong in [
        r#","layers":{"4d_physics":{"1":"a"}}"#,
        r#","layers":{"2d_render":{"21":"a"}}"#,
        r#","layers":{"3d_physics":{"one":"a"}}"#,
    ] {
        let code = refused(&writer, &request("change_settings", &params(&first, wrong)));
        assert!(code.is_some(), "{wrong}");
    }
    let asked =
        r#","layers":{"3d_physics":{"1":"world","2":"player"},"2d_navigation":{"32":"air"}}"#;
    done(&writer, "change_settings", &params(&first, asked))?;
    let now = done(&asking, "read_settings", "{}")?;
    let held = now.get("layers").and_then(Json::write);
    let expected = r#"{"3d_physics":{"1":"world","2":"player"},"2d_navigation":{"32":"air"}}"#;
    assert_eq!(held.as_deref(), Some(expected));
    let gone = r#","layers":{"3d_physics":{"1":null},"2d_navigation":{"32":""}}"#;
    done(&writer, "change_settings", &params(&revision(&now)?, gone))?;
    let now = done(&asking, "read_settings", "{}")?;
    let held = now.get("layers").and_then(Json::write);
    assert_eq!(held.as_deref(), Some(r#"{"3d_physics":{"2":"player"}}"#));
    Ok(())
}
