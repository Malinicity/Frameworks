//! A tool of the Godot editor: it reads the selection, says what it would
//! change, and the editor does it as one action it can undo.

use crate::desk::Desk;
use crate::support::{Made, Outcome};
use crate::{TURN, catalog, expect, launch, repository, store_of};
use builder::{Profile, connect, install_tools};
use compiler::{Input, Origin, compile};
use std::fs;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use visual::authoring::{Refactor, TunnelDraft, Usage};
use visual::document::GraphId;
use visual::graph::{
    Builtin, DataType, Element, Float, Flow, Kind, Literal, NodeId, Parts, Pin, Service,
};
use visual::semantic::{Carries, Settings};

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"One\" type=\"Node2D\" parent=\".\"]\nposition = Vector2(1, 1)\n\n[node name=\"Two\" type=\"Node2D\" parent=\".\"]\nposition = Vector2(2, 2)\n\n[node name=\"Rest\" type=\"Node\" parent=\".\"]\n";
const THING: &str =
    "[gd_resource type=\"Resource\" format=3 uid=\"uid://btools1thing\"]\n\n[resource]\n";
const PLUGIN: &str =
    "[plugin]\nname=\"probe\"\ndescription=\"\"\nauthor=\"\"\nversion=\"1\"\nscript=\"probe.gd\"\n";
const PROBE: &str = r#"@tool
extends EditorPlugin
var tools = preload("res://addons/frameworks_bridge/tools.gd").new()

func _enter_tree():
	_probe.call_deferred()

func pick(names):
	var selection = EditorInterface.get_selection()
	selection.clear()
	var root = EditorInterface.get_edited_scene_root()
	for name in names:
		selection.add_node(root.get_node(name))

func places():
	var root = EditorInterface.get_edited_scene_root()
	return [root.get_node("One").position, root.get_node("Two").position]

func _probe():
	while EditorInterface.get_resource_filesystem().is_scanning():
		await get_tree().process_frame
	EditorInterface.open_scene_from_path("res://top.tscn")
	await get_tree().process_frame
	print("CLASS ", ClassDB.class_exists("Tidy"))
	print("OFFERED ", tools.offered())
	pick(["One", "Two", "Rest"])
	var held = tools.plan("Tidy", "gather")
	print("CLASS ", ClassDB.class_exists("Tidy"))
	for line in tools.shown(held): print("PLANS ", line)
	print("STILL ", places())
	print("APPLY '", tools.apply(held), "' ", places())
	var actions = EditorInterface.get_editor_undo_redo()
	var root = EditorInterface.get_edited_scene_root()
	var history = actions.get_history_undo_redo(actions.get_object_history_id(root))
	history.undo()
	print("UNDO ", places())
	history.redo()
	print("REDO ", places())
	history.undo()
	held = tools.plan("Tidy", "gather")
	pick(["One"])
	print("OTHER '", tools.apply(held), "' ", places())
	held = tools.plan("Tidy", "gather")
	root.get_node("One").position = Vector2(5, 5)
	print("CHANGED '", tools.apply(held), "' ", places())
	print("STOPPED ", tools.plan("Tidy", "refuse").why, " ", places())
	held = tools.plan("Tidy", "rename")
	for line in tools.shown(held): print("PLANS ", line)
	print("APPLY '", tools.apply(held), "' ", FileAccess.file_exists("res://kept/thing.tres"), FileAccess.file_exists("res://thing.tres"), " ", load("uid://btools1thing").resource_path)
	history = actions.get_history_undo_redo(EditorUndoRedoManager.GLOBAL_HISTORY)
	history.undo()
	print("UNDO ", FileAccess.file_exists("res://kept/thing.tres"), FileAccess.file_exists("res://thing.tres"))
	history.redo()
	print("TWICE '", tools.plan("Tidy", "rename").why, "'")
	print("PROBED")
"#;

fn node_of(origin: &Origin) -> Option<(GraphId, NodeId)> {
    match origin {
        Origin::Node { graph, node, .. } => Some((*graph, *node)),
        _ => None,
    }
}

/// A document of tools: one gathers the selected nodes, one fails after it
/// said what it wanted, one renames a file.
fn document() -> Made<Desk> {
    let mut desk = Desk::new(0x182)?;
    let settings = Settings {
        library: Some("Tidy".into()),
        tool: true,
        ..Settings::default()
    };
    desk.fixture.commit(&Refactor::Configure(settings))?;
    let plane = desk.taken("Node2D")?;
    for (name, fails) in [("gather", false), ("refuse", true)] {
        let body = desk.fixture.function(name, Vec::new(), Vec::new())?;
        let graph = body.graph;
        let chosen = desk.put(graph, Kind::Service(Service::Selected, Some(plane)))?;
        let nodes = desk.pin(graph, chosen, true, 0)?;
        let of = DataType::List(Element::Object(plane));
        let each = desk.put(graph, Kind::Flow(Flow::Each(of)))?;
        desk.give(graph, nodes, each, 0)?;
        let set = desk.uses(graph, ("Node2D", "position"), Usage::Set)?;
        let node = desk.pin(graph, each, true, 0)?;
        desk.wire(graph, node, (set, Pin::Target))?;
        let spot = [9.0, 4.0].map(Float::new);
        let [Some(x), Some(y)] = spot else {
            return Err("no number".into());
        };
        let place = Literal::Builtin(Builtin::Vector2, Parts::Reals([x, y].into()));
        desk.fixed(graph, place, set, 0)?;
        desk.chain(graph, &[body.entry, chosen, each])?;
        desk.wire(graph, (each, Pin::Body), (set, Pin::Enter))?;
        if fails {
            let fail = desk.put(graph, Kind::Flow(Flow::Fail))?;
            desk.wire(graph, (each, Pin::Completed), (fail, Pin::Enter))?;
        }
    }
    let body = desk.fixture.function("rename", Vec::new(), Vec::new())?;
    let rename = desk.put(body.graph, Kind::Service(Service::Rename, None))?;
    for (at, path) in ["res://thing.tres", "res://kept/thing.tres"]
        .iter()
        .enumerate()
    {
        desk.fixed(body.graph, Literal::Text((*path).into()), rename, at)?;
    }
    desk.chain(body.graph, &[body.entry, rename])?;
    Ok(desk)
}

#[test]
fn the_editor_shows_applies_and_undoes_what_a_tool_plans() -> Outcome {
    let desk = document()?;
    let catalog = catalog::catalog()?;
    // Alone in the project: the game has nothing to build of it.
    let documents = [&desk.fixture.authoring];
    let input = Input::tools(documents).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let project = repository().join("target/game-project-tools");
    launch::clear(&project)?;
    fs::create_dir_all(project.join("addons/probe"))?;
    fs::create_dir_all(project.join("kept"))?;
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        install_tools(&built.generation, &made, &project)?;
        install_tools(&built.generation, &made, &project)?;
    }
    connect(&project)?;
    launch::prepare(&project, "extends SceneTree\n")?;
    for (name, text) in [
        ("top.tscn", SCENE),
        ("thing.tres", THING),
        ("kept/keep.txt", ""),
        ("addons/probe/plugin.cfg", PLUGIN),
        ("addons/probe/probe.gd", PROBE),
    ] {
        fs::write(project.join(name), text)?;
    }
    let file = project.join("project.godot");
    let mut text = fs::read_to_string(&file)?;
    text.push_str("\n[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/frameworks_bridge/plugin.cfg\", \"res://addons/probe/plugin.cfg\")\n");
    fs::write(&file, text)?;
    let log = project.join("editor.log");
    let sink = fs::File::create(&log)?;
    let mut editor = Command::new(launch::godot()?)
        .args(["--headless", "--editor", "--path"])
        .arg(&project)
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .spawn()?;
    let began = Instant::now();
    let mut said = String::new();
    while !said.contains("PROBED") && began.elapsed() < Duration::from_secs(90) {
        std::thread::sleep(Duration::from_millis(100));
        said = fs::read_to_string(&log)?;
        if editor.try_wait()?.is_some() {
            break;
        }
    }
    drop(editor.kill());
    editor.wait()?;
    expect(
        &said,
        &[
            "CLASS false",
            "OFFERED [[\"Tidy\", \"gather\"], [\"Tidy\", \"refuse\"], [\"Tidy\", \"rename\"]]",
            "CLASS true",
            "PLANS One · position: (1.0, 1.0) → (9.0, 4.0)",
            "PLANS Two · position: (2.0, 2.0) → (9.0, 4.0)",
            "STILL [(1.0, 1.0), (2.0, 2.0)]",
            "APPLY '' [(9.0, 4.0), (9.0, 4.0)]",
            "UNDO [(1.0, 1.0), (2.0, 2.0)]",
            "REDO [(9.0, 4.0), (9.0, 4.0)]",
            "OTHER 'The selection is not the one",
            "CHANGED 'One changed since",
            "STOPPED The tool stopped (Failed)",
            "PLANS res://thing.tres → res://kept/thing.tres",
            "APPLY '' truefalse res://kept/thing.tres",
            "UNDO falsetrue",
            "TWICE 'The project has no file res://thing.tres'",
        ],
    );
    // Nothing of it is where the engine looks or what it exports.
    assert!(project.join("frameworks_tools/.gdignore").is_file());
    let listed = fs::read_to_string(project.join(".godot/extension_list.cfg"));
    assert!(!listed.is_ok_and(|text| text.contains("frameworks_tools")));
    // The game of a project that only has tools has nothing in it.
    let game = compile(&Input::project(documents)?.against(Some(&catalog)))?;
    assert!(game.api.is_empty() && !game.tools);
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    store_of(Profile::Debug)?.build(&game, Profile::Debug, &AtomicBool::new(false))?;
    Ok(())
}

#[test]
fn a_game_that_reaches_the_editor_through_a_macro_is_refused_with_the_way() -> Outcome {
    let mut desk = Desk::new(0x183)?;
    let made = desk.fixture.commit(&Refactor::CreateMacro)?;
    let (used, body) = made.symbol.zip(made.graph).ok_or("no macro")?;
    let tunnel = |name: &str| TunnelDraft {
        id: None,
        name: name.into(),
        carries: Carries::Execution,
    };
    desk.fixture.commit(&Refactor::SetTunnels {
        id: used,
        inputs: vec![tunnel("in")],
        outputs: vec![tunnel("out")],
    })?;
    let declared = desk.fixture.authoring.symbols().expansion(used);
    let declared = declared.ok_or("no declaration")?;
    let enter = Pin::Port(declared.inputs.first().ok_or("no input")?.id);
    let leave = Pin::Port(declared.outputs.first().ok_or("no output")?.id);
    let stop = desk.uses(body, ("EditorInterface", "stop_playing_scene"), Usage::Call)?;
    let inputs = desk.node(body, |kind| kind == Kind::Inputs(used))?;
    let outputs = desk.node(body, |kind| kind == Kind::Outputs(used))?;
    desk.wire(body, (inputs, enter), (stop, Pin::Enter))?;
    desk.wire(body, (stop, Pin::Next), (outputs, leave))?;
    let inner = desk.fixture.function("inner", Vec::new(), Vec::new())?;
    let outer = desk.fixture.function("outer", Vec::new(), Vec::new())?;
    let expand = desk.put(inner.graph, Kind::Expand(used))?;
    desk.wire(inner.graph, (inner.entry, Pin::Next), (expand, enter))?;
    let call = desk.put(outer.graph, Kind::Call(inner.id))?;
    desk.chain(outer.graph, &[outer.entry, call])?;
    let catalog = catalog::catalog()?;
    let input = Input::project([&desk.fixture.authoring])?;
    let refused = compile(&input.against(Some(&catalog))).err();
    let refused = refused.ok_or("the game has the editor")?;
    assert_eq!(refused.reason.id(), "FC0027");
    let at = refused.origin.as_ref().and_then(node_of);
    assert_eq!(at, Some((body, stop)));
    let way: Vec<_> = refused.others.iter().filter_map(node_of).collect();
    assert_eq!(way, [(outer.graph, call)]);
    Ok(())
}
