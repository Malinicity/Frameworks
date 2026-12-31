//! `run_game` and `debug_game` of the machine interface, against a real
//! headless game.

use super::with_engine::{Program, program};
use super::*;
use crate::api::{Permission, Permissions, Toolchain, Workspace, answer};
use crate::studio::run::unattended::LINGER;
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

const PROJECT: &str = "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Probe\" type=\"Probe\"]\n";

pub(super) fn asked(
    workspace: &Workspace,
    verb: &str,
    params: &str,
) -> Result<Json, Box<dyn Error>> {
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

/// A disposable project of one document, which may be built and run.
pub(super) fn made(
    project: &str,
    scene: &str,
) -> Result<(Scratch, Workspace, Program), Box<dyn Error>> {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    // In the target folder the test itself was built in.
    let test = std::env::current_exe()?;
    let target = test.ancestors().nth(3).ok_or("no target folder")?;
    let state = target.join("editor-api-run");
    // The catalog of this engine, which the build reads the document against.
    // The tests run side by side and share this folder, so the engine describes
    // itself into it once: a second writer would clash with a reader.
    static CATALOG: OnceLock<Result<visual::catalog::Catalog, String>> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| {
        let never = AtomicBool::new(false);
        let held = builder::refresh(&state.join("build"), Some(Path::new(&engine)), &never);
        held.map_err(|why| why.to_string())
    });
    let program = program(catalog.as_ref().map_err(Clone::clone)?)?;
    let data = program.draft.authoring.snapshot();
    let data = data.map_err(|_| "it did not save")?;
    let encoded = visual::document::encode(&data).map_err(|_| "not encoded")?;
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), project)?;
    fs::write(scratch.file("main.tscn"), scene)?;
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
    Ok((scratch, workspace, program))
}

/// A node that says what it sees of its view and of the pointer.
const SEEN: &str = r#"use godot::classes::{InputEvent, InputEventMouseMotion};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ViewSeen {
    base: Base<Node>,
}

#[godot_api]
impl INode for ViewSeen {
    fn ready(&mut self) {
        let view = self.base().get_viewport();
        let size = view.map_or(Vector2::ZERO, |held| held.get_visible_rect().size);
        let window = self.base().get_window();
        let window = window.map_or(Vector2i::ZERO, |held| held.get_size());
        let (size, window) = (size.to_string(), window.to_string());
        say(&["[seen] view ", &size, " window ", &window]);
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        if let Ok(moved) = event.try_cast::<InputEventMouseMotion>() {
            say(&["[seen] pointer ", &moved.get_position().to_string()]);
        }
    }
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.concat().to_variant()]);
}
"#;

/// A window twice the size of the view it shows, stretched to it.
const VIEW: &str = "\n[display]\nwindow/size/viewport_width=640\n\
    window/size/viewport_height=360\nwindow/size/window_width_override=1280\n\
    window/size/window_height_override=720\nwindow/stretch/mode=\"canvas_items\"\n";

/// A run without a window gives the game the view a windowed one has, from
/// the first `_ready`: the window the project asks for, and its stretch.
#[test]
#[ignore = "builds the game library with the engine"]
fn a_run_without_a_window_has_the_view_of_the_project() -> Result<(), Box<dyn Error>> {
    let scene = "[gd_scene format=3]\n\n[node name=\"Seen\" type=\"ViewSeen\"]\n";
    let (scratch, workspace, _) = made(&[PROJECT, VIEW].concat(), scene)?;
    fs::create_dir_all(scratch.file("rust_modules"))?;
    fs::write(scratch.file("rust_modules/view_seen.rs"), SEEN)?;
    let params = r#"{"seconds":2,"headless":true,"input":[{"at":500,"x":1200,"y":600}]}"#;
    let ran = asked(&workspace, "run_game", params)?;
    let ran = ran.write().ok_or("not written")?;
    let view = "[seen] view (640, 360) window (1280, 720)";
    assert!(ran.contains(view), "{ran}");
    assert!(ran.contains("[seen] pointer (600, 300)"), "{ran}");
    Ok(())
}

/// A button of the view that says when it is pressed.
const CLICKED: &str = r#"use godot::classes::Button;
use godot::global::Error;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ClickSeen {
    base: Base<Node>,
}

#[godot_api]
impl INode for ClickSeen {
    fn ready(&mut self) {
        let mut button = self.base().get_node_as::<Button>("Play");
        let pressed = Callable::from_fn("clicked", |_| {
            say("[seen] clicked");
            Variant::nil()
        });
        if button.connect("pressed", &pressed) != Error::OK {
            say("[seen] not connected");
        }
    }
}

fn say(line: &str) {
    godot::global::print(&[line.to_variant()]);
}
"#;

/// A step with a `button` clicks the control under it, as a mouse does, through
/// the stretch of the view.
#[test]
#[ignore = "builds the game library with the engine"]
fn a_step_with_a_button_clicks_the_control_there() -> Result<(), Box<dyn Error>> {
    let scene = "[gd_scene format=3]\n\n[node name=\"Seen\" type=\"ClickSeen\"]\n\n\
        [node name=\"Play\" type=\"Button\" parent=\".\"]\n\
        offset_right = 200.0\noffset_bottom = 100.0\nfocus_mode = 0\n";
    let (scratch, workspace, _) = made(&[PROJECT, VIEW].concat(), scene)?;
    fs::create_dir_all(scratch.file("rust_modules"))?;
    fs::write(scratch.file("rust_modules/click_seen.rs"), CLICKED)?;
    let params =
        r#"{"seconds":2,"headless":true,"input":[{"at":500,"x":100,"y":100,"button":"left"}]}"#;
    let ran = asked(&workspace, "run_game", params)?;
    let ran = ran.write().ok_or("not written")?;
    assert!(ran.contains("[seen] clicked"), "{ran}");
    Ok(())
}

/// With the real engine and Cargo: run by name, it takes minutes.
#[test]
#[ignore = "builds the game library with the engine"]
fn the_game_is_run_and_debugged_for_a_time_and_is_gone() -> Result<(), Box<dyn Error>> {
    let (_scratch, workspace, program) = made(PROJECT, SCENE)?;
    let ran = asked(&workspace, "run_game", r#"{"seconds":15}"#)?;
    assert_eq!(text(&ran, "ended"), Some("time_limit"), "{:?}", ran.write());
    assert!(!ran.get("log").ok_or("no log")?.list().is_empty());

    // The time asked for is the game's: a step near its end is still given,
    // however long the engine took to start.
    let params = r#"{"seconds":2,"input":[{"at":1900,"x":1,"y":1}]}"#;
    let late = asked(&workspace, "run_game", params)?;
    let late = late.write().ok_or("not written")?;
    assert!(late.contains("[input] every step was applied"), "{late}");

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

/// The game's time, in milliseconds, at which a run says it gave `what`.
fn given(log: &[Json], what: &str) -> Option<u64> {
    log.iter().filter_map(Json::text).find_map(|line| {
        let (at, said) = line.strip_prefix("[input] ")?.split_once(" ms ")?;
        (said == what).then(|| at.parse().ok()).flatten()
    })
}

/// A breakpoint reached only while the game plays is reached with the `scene`
/// and `input` of `run_game`, and the time the game is held there is none of
/// its own: it is not cut short, and each step is given at its time.
#[test]
#[ignore = "builds the game library with the engine"]
fn a_game_held_at_a_breakpoint_is_still_driven_at_its_own_time() -> Result<(), Box<dyn Error>> {
    let empty = "[gd_scene format=3]\n\n[node name=\"Empty\" type=\"Node\"]\n";
    let (scratch, workspace, mut program) = made(PROJECT, empty)?;
    fs::write(scratch.file("play.tscn"), SCENE)?;
    // `after` runs when the wait the probe starts with is over, in play.
    program.waits_a_second()?;
    let data = program.draft.authoring.snapshot();
    let data = data.map_err(|_| "it did not save")?;
    let encoded = visual::document::encode(&data).map_err(|_| "not encoded")?;
    fs::write(scratch.file("probe.fwdoc"), encoded)?;
    let params = [
        r#"{"breakpoints":[{"path":"probe.fwdoc","graph":"#,
        &program.graph.number().to_string(),
        r#","node":"#,
        &program.after.number().to_string(),
        r#"}],"seconds":3,"steps":["continue","continue","continue"],"#,
        r#""scene":"res://play.tscn","input":"#,
        r#"[{"at":1800,"action":"ui_accept","for":500}]}"#,
    ]
    .concat();
    // Longer than the run: counted, it would end the game, or give the press
    // and the release at once.
    LINGER.set(Duration::from_secs(4));
    let debugged = asked(&workspace, "debug_game", &params);
    LINGER.set(Duration::ZERO);
    let debugged = debugged?;
    let said = debugged.write();
    assert_eq!(text(&debugged, "ended"), Some("time_limit"), "{said:?}");
    assert!(!debugged.get("stops").ok_or("no stops")?.list().is_empty());
    let log = debugged.get("log").ok_or("no log")?.list();
    let pressed = given(log, "ui_accept pressed=true");
    let released = given(log, "ui_accept pressed=false");
    let at = |held: Option<u64>, from: u64| held.is_some_and(|at| at >= from && at < from + 500);
    assert!(at(pressed, 1800) && at(released, 2300), "{said:?}");
    Ok(())
}

/// A panel the pointer goes through, a player that walks by itself and a tree
/// whose machine enters `idle`.
const WATCHED: &str = r#"[gd_scene format=3]

[sub_resource type="Animation" id="walk"]
length = 1.0
loop_mode = 1

[sub_resource type="AnimationLibrary" id="lib"]
_data = {
&"walk": SubResource("walk")
}

[sub_resource type="AnimationNodeAnimation" id="clip"]
animation = &"walk"

[sub_resource type="AnimationNodeStateMachineTransition" id="go"]
advance_mode = 2

[sub_resource type="AnimationNodeStateMachine" id="machine"]
states/idle/node = SubResource("clip")
transitions = ["Start", "idle", SubResource("go")]

[node name="Seen" type="Node"]

[node name="Hud" type="CanvasLayer" parent="."]

[node name="Shade" type="ColorRect" parent="Hud"]
offset_left = 10.0
offset_top = 20.0
offset_right = 110.0
offset_bottom = 60.0
mouse_filter = 2

[node name="Walker" type="AnimationPlayer" parent="."]
libraries = {
&"": SubResource("lib")
}
autoplay = "walk"

[node name="Source" type="AnimationPlayer" parent="."]
libraries = {
&"": SubResource("lib")
}

[node name="Machine" type="AnimationTree" parent="."]
tree_root = SubResource("machine")
anim_player = NodePath("../Source")
"#;

/// What a run without a window is asked to watch is answered as it is at that
/// time: each control where a click of `input` would find it, and what each
/// named player plays.
#[test]
#[ignore = "builds the game library with the engine"]
fn a_run_answers_what_it_is_asked_to_watch() -> Result<(), Box<dyn Error>> {
    let (_scratch, workspace, _) = made(&[PROJECT, VIEW].concat(), WATCHED)?;
    let params = concat!(
        r#"{"seconds":3,"headless":true,"watch":[{"at":1000,"controls":true,"#,
        r#""players":["Walker","Seen/Machine","Nobody"],"#,
        r#""calls":[{"node":"Walker","method":"get_name"},"#,
        r#"{"node":"Walker","method":"has_animation","args":"[\"walk\"]"},"#,
        r#"{"node":"Walker","method":"nothing_of_the_kind"}]}]}"#,
    );
    let ran = asked(&workspace, "run_game", params)?;
    let said = ran.write().ok_or("not written")?;
    let watched = ran.get("watched").ok_or(said.clone())?.list();
    let held = |name: &str, value: &str| {
        let found = watched.iter().find(|held| text(held, name) == Some(value));
        found.and_then(Json::write).ok_or_else(|| said.clone())
    };
    let shade = held("control", "/root/Seen/Hud/Shade")?;
    for part in [
        r#""class":"ColorRect""#,
        r#""rect":[20,40,200,80]"#,
        r#""visible":true"#,
        r#""mouse_filter":"ignore""#,
    ] {
        assert!(shade.contains(part), "{shade}");
    }
    let walker = held("player", "/root/Seen/Walker")?;
    assert!(walker.contains(r#""clip":"walk""#), "{walker}");
    assert!(walker.contains(r#""playing":true"#), "{walker}");
    let machine = held("player", "/root/Seen/Machine")?;
    assert!(machine.contains(r#""state":"idle""#), "{machine}");
    let nobody = held("player", "Nobody")?;
    assert!(nobody.contains(r#""found":false"#), "{nobody}");
    // What a function gave is the engine's own text of it.
    let named = held("method", "get_name")?;
    assert!(named.contains(r#""value":"&\"Walker\"""#), "{named}");
    let has = held("method", "has_animation")?;
    assert!(has.contains(r#""value":"true""#), "{has}");
    let none = held("method", "nothing_of_the_kind")?;
    assert!(none.contains(r#""found":false"#), "{none}");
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
