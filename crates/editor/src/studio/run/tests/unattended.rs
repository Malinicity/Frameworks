//! `run_game` and `debug_game` of the machine interface, against a real
//! headless game.

use super::with_engine::program;
use super::*;
use crate::api::{Permission, Permissions, Toolchain, Workspace, answer};
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;

const PROJECT: &str = "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Probe\" type=\"Probe\"]\n";

fn asked(workspace: &Workspace, verb: &str, params: &str) -> Result<Json, Box<dyn Error>> {
    let request = [
        r#"{"version":1,"id":"p","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat();
    let response = answer(workspace, request.as_bytes());
    let written = response.write(workspace.limits().response).text;
    let held = parse_json(&written).ok_or("not JSON")?;
    let receipt = held.get("receipt").and_then(|held| held.get("result"));
    Ok(receipt.ok_or(written.clone())?.clone())
}

fn text<'a>(held: &'a Json, name: &str) -> Option<&'a str> {
    held.get(name).and_then(Json::text)
}

/// With the real engine and Cargo: run by name, it takes minutes.
#[test]
#[ignore = "builds the game library with the engine"]
fn the_game_is_run_and_debugged_for_a_time_and_is_gone() -> Result<(), Box<dyn Error>> {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-api-run");
    let state = std::path::absolute(state)?;
    // The catalog of this engine, which the build reads the document against.
    let never = AtomicBool::new(false);
    let store = state.join("build");
    let catalog = builder::refresh(&store, Some(Path::new(&engine)), &never)?;
    let program = program(&catalog)?;
    let data = program.draft.authoring.snapshot();
    let data = data.map_err(|_| "it did not save")?;
    let encoded = visual::document::encode(&data).map_err(|_| "not encoded")?;
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), PROJECT)?;
    fs::write(scratch.file("main.tscn"), SCENE)?;
    fs::write(scratch.file("probe.fwdoc"), encoded)?;
    let permissions = Permissions::of(&[
        Permission::Read,
        Permission::Compile,
        Permission::Execute,
        Permission::WriteArtifact,
    ]);
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        trust: true,
        state: Some(state),
        ..Toolchain::default()
    };
    let workspace = Workspace::open(scratch.path(), permissions);
    let workspace = workspace.map_err(|why| why.message)?.with(toolchain);

    let ran = asked(&workspace, "run_game", r#"{"seconds":15}"#)?;
    assert_eq!(text(&ran, "ended"), Some("time_limit"), "{:?}", ran.write());
    assert!(!ran.get("log").ok_or("no log")?.list().is_empty());

    let graph = program.graph.number();
    let params = [
        r#"{"breakpoints":[{"path":"probe.fwdoc","graph":"#,
        &graph.to_string(),
        r#","node":"#,
        &program.stops.number().to_string(),
        r#"}],"seconds":60,"steps":["continue","over"],"locals":true}"#,
    ]
    .concat();
    let debugged = asked(&workspace, "debug_game", &params)?;
    let said = debugged.write();
    assert_eq!(text(&debugged, "ended"), Some("stopped"), "{said:?}");
    let stops = debugged.get("stops").ok_or("no stops")?.list();
    let reasons: Vec<_> = stops
        .iter()
        .filter_map(|held| text(held, "reason"))
        .collect();
    assert_eq!(reasons, ["breakpoint", "breakpoint", "step"], "{said:?}");
    let at = |stop: usize| -> Option<i64> {
        let nodes = stops.get(stop)?.get("nodes")?.list();
        nodes.first()?.get("node")?.whole()
    };
    let stopped = i64::try_from(program.stops.number())?;
    assert_eq!(at(0), Some(stopped), "{said:?}");
    let stepped = i64::try_from(program.tells.number())?;
    assert_eq!(at(2), Some(stepped), "{said:?}");
    let stack = stops.first().and_then(|held| held.get("stack"));
    let frame = stack.and_then(|held| held.list().first().cloned());
    let values = frame.as_ref().and_then(|held| held.get("values"));
    assert!(
        values.is_some_and(|held| !held.list().is_empty()),
        "{said:?}"
    );

    let source = asked(&workspace, "read_source", r#"{"path":"probe.fwdoc"}"#)?;
    let files = source.get("files").ok_or("no files")?.list();
    assert!(!files.is_empty(), "{:?}", source.write());
    let synced = asked(&workspace, "sync_catalog", "{}")?;
    assert!(synced.get("classes").and_then(Json::whole) > Some(0));
    Ok(())
}

/// The templates need the catalog of an engine that described itself.
#[test]
#[ignore = "asks the engine for its interface"]
fn a_project_is_created_beside_without_trust() -> Result<(), Box<dyn Error>> {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let state = scratch.file("state");
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        state: Some(state.clone()),
        preferences: Some(scratch.file("preferences.txt")),
        ..Toolchain::default()
    };
    let permissions = Permissions::of(&[Permission::Create]);
    let workspace = Workspace::open(scratch.path(), permissions);
    let workspace = workspace.map_err(|why| why.message)?.with(toolchain);
    let name = ["created-", &crate::storage::nonce().to_string()].concat();
    let params = [r#"{"name":""#, &name, r#""}"#].concat();
    // Without a catalog nothing is written.
    assert!(asked(&workspace, "create_project", &params).is_err());
    let never = AtomicBool::new(false);
    let engine = workspace.toolchain().godot.clone();
    builder::refresh(&state.join("build"), engine.as_deref(), &never)?;
    let made = asked(&workspace, "create_project", &params)?;
    let root = PathBuf::from(text(&made, "root").ok_or("no root")?);
    let written = root.join("project.godot").is_file();
    let around = |held: &Path| held.parent().map(fs::canonicalize).and_then(Result::ok);
    let beside = around(&root) == around(scratch.path());
    fs::remove_dir_all(&root)?;
    assert!(written && beside);
    assert!(!scratch.file("preferences.txt").exists());
    Ok(())
}
