//! A tool of the Godot editor: it reads the selection, says what it would
//! change, and the editor does it as one action it can undo.

use crate::desk::Desk;
use crate::support::{Made, Outcome, port};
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
    Builtin, DataType, Element, Float, Flow, Kind, Literal, NodeId, Parts, Pin, Service, SymbolId,
    ValueType,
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
	var whole = [["set", EditorInterface.get_edited_scene_root(), "position", Vector2.ZERO, Vector2.ONE]]
	print("ROOT ", tools.shown({"changes": whole}))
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
	_scripted(history)
	print("STOPPED ", tools.plan("Tidy", "refuse").why, " ", places())
	held = tools.plan("Tidy", "rename")
	for line in tools.shown(held): print("PLANS ", line)
	print("APPLY '", tools.apply(held), "' ", FileAccess.file_exists("res://kept/thing.tres"), FileAccess.file_exists("res://thing.tres"), " ", load("uid://btools1thing").resource_path)
	history = actions.get_history_undo_redo(EditorUndoRedoManager.GLOBAL_HISTORY)
	history.undo()
	print("UNDO ", FileAccess.file_exists("res://kept/thing.tres"), FileAccess.file_exists("res://thing.tres"))
	history.redo()
	print("TWICE '", tools.plan("Tidy", "rename").why, "'")
	history.undo()
	_dependents(history)
	_outgoing_paths(history)
	await _moves(history)
	print("PROBED")
	# The editor ends as it does when a person closes it.
	get_tree().quit()

func have(path):
	return FileAccess.file_exists("res://" + path)

# A move that would leave another file pointing at nothing is not made.
func _dependents(history):
	var scene = "[gd_scene format=3]\n\n[ext_resource type=\"Resource\" path=\"res://thing.tres\" id=\"1\"]\n\n[node name=\"Main\" type=\"Node\"]\nmetadata/held = ExtResource(\"1\")\n"
	var cases = {
		"uses.tscn": scene,
		"byid.gd": "extends Node\n\nfunc held():\n\treturn load(\"uid://btools1thing\")\n",
		"near.gd": "extends Node\n\nconst THING = preload(\"thing.tres\")\n",
		"game.fwdoc": "a document of the game\nres://thing.tres\n",
	}
	for named in cases:
		_write("res://" + named, cases[named])
		print("USED ", named, " ", tools.plan("Tidy", "rename").why)
		DirAccess.remove_absolute("res://" + named)
	# A binary resource says what it refers to only through the engine.
	var holder = Resource.new()
	holder.set_meta("held", load("res://thing.tres"))
	ResourceSaver.save(holder, "res://holder.res")
	holder = null
	print("USED holder.res ", tools.plan("Tidy", "rename").why)
	DirAccess.remove_absolute("res://holder.res")
	# One that appears between the plan and the change, or before an undo.
	var held = tools.plan("Tidy", "rename")
	_write("res://uses.tscn", scene)
	print("SINCE '", tools.apply(held), "' ", have("thing.tres"), have("kept/thing.tres"))
	DirAccess.remove_absolute("res://uses.tscn")
	held = tools.plan("Tidy", "rename")
	print("FREE '", tools.apply(held), "' ", have("kept/thing.tres"))
	_write("res://uses.tscn", scene.replace("res://thing.tres", "res://kept/thing.tres"))
	history.undo()
	print("HELD ", have("thing.tres"), have("kept/thing.tres"))
	DirAccess.remove_absolute("res://uses.tscn")
	history.redo()
	history.undo()
	print("FREED ", have("thing.tres"), have("kept/thing.tres"))

# A script whose own loads would mean something else in another folder stays.
func _outgoing_paths(history):
	# The editor instantiates only the scripts of tools.
	var relative = "@tool\nextends Node\nconst THING = preload(\"thing.tres\")\n"
	var rooted = "@tool\nextends Node\nconst THING = preload(\"res://thing.tres\")\n"
	_write("res://moving.gd", relative)
	_write("res://absolute.gd", rooted)
	var source := load("res://moving.gd") as Script
	assert(source != null and source.can_instantiate())
	var move = [["move", "res://moving.gd", "res://kept/moving.gd"]]
	var version = history.get_version()
	var bytes := FileAccess.get_sha256("res://moving.gd")
	var id := ResourceLoader.get_resource_uid("res://moving.gd")
	var denied = tools._expand(move)
	print("OUTGOING ", denied.why)
	var asked = {"why": "", "title": "Outgoing", "chosen": null, "changes": move, "moves": []}
	tools.apply(asked)
	print("UNMOVED ", FileAccess.get_sha256("res://moving.gd") == bytes, ResourceLoader.get_resource_uid("res://moving.gd") == id, " ", have("kept/moving.gd"), " ", history.get_version() == version)
	var same = tools._expand([["move", "res://moving.gd", "res://renamed.gd"]])
	var absolute = [["move", "res://absolute.gd", "res://kept/absolute.gd"]]
	var expanded = tools._expand(absolute)
	if not denied.why.is_empty() and same.why == "" and expanded.why == "":
		print("OUTGOING CONTROLS PASS")
	# The engine also reads an include of a shader and an entry of a text
	# resource from the folder of the file that writes them.
	_write("res://common.gdshaderinc", "float half(float x) { return x * 0.5; }\n")
	_write("res://glow.gdshader", "shader_type canvas_item;\n#include \"common.gdshaderinc\"\n")
	_write("res://close.tres", "[gd_resource type=\"Resource\" format=3]\n\n[ext_resource type=\"Gradient\" path=\"thing.tres\" id=\"1\"]\n\n[resource]\n")
	for file in ["glow.gdshader", "close.tres", "common.gdshaderinc"]:
		print("WRITTEN ", tools._expand([["move", "res://" + file, "res://kept/" + file]]).why)
	for file in ["common.gdshaderinc", "glow.gdshader", "close.tres"]:
		DirAccess.remove_absolute("res://" + file)
		DirAccess.remove_absolute("res://" + file + ".uid")
	# A model names its buffers, materials and images from its own folder.
	_write("res://part.gltf", "{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"uri\":\"data:application/octet-stream;base64,AA==\",\"byteLength\":1},{\"uri\":\"part%20data.bin\",\"byteLength\":1}]}")
	_write("res://shape.obj", "mtllib shape.mtl\nv 0 0 0\n")
	_write("res://shape.mtl", "newmtl skin\nmap_Kd -o 0 0 0 skin.png\n")
	_write("res://part data.bin", "0")
	for file in ["part.gltf", "shape.obj", "shape.mtl", "part data.bin"]:
		print("MODEL ", tools._expand([["move", "res://" + file, "res://kept/" + file]]).why)
	for file in ["part.gltf", "shape.obj", "shape.mtl", "part data.bin"]:
		DirAccess.remove_absolute("res://" + file)
	# Looked at again when it is applied, and when it is undone.
	var plan = {"why": "", "title": "Absolute", "chosen": null, "changes": absolute, "moves": expanded.rows}
	_write("res://absolute.gd", relative)
	print("EDITED '", tools.apply(plan), "' ", have("absolute.gd"), have("kept/absolute.gd"), " ", history.get_version() == version)
	_write("res://absolute.gd", rooted)
	plan.moves = tools._expand(absolute).rows
	print("MOVED '", tools.apply(plan), "' ", have("absolute.gd"), have("kept/absolute.gd"))
	_write("res://kept/absolute.gd", "extends Node\n\nfunc held():\n\treturn load(\"keep.txt\")\n")
	history.undo()
	print("STAYED ", have("absolute.gd"), have("kept/absolute.gd"))
	history.redo()
	_write("res://kept/absolute.gd", rooted)
	history.undo()
	print("HOMED ", have("absolute.gd"), have("kept/absolute.gd"))
	for path in ["res://moving.gd", "res://absolute.gd"]:
		DirAccess.remove_absolute(path)
		DirAccess.remove_absolute(path + ".uid")

# A script that comes to take over properties is never run by a tool.
func _scripted(history):
	var one = EditorInterface.get_edited_scene_root().get_node("One")
	var script = GDScript.new()
	script.source_code = "@tool\nextends Node2D\nstatic var reads := 0\nfunc _get(property):\n\tif property == &\"position\": reads += 1\n\treturn null\n"
	script.reload()
	var held = tools.plan("Tidy", "gather")
	one.set_script(script)
	print("SCRIPTED '", tools.apply(held), "' ", script.reads)
	one.set_script(null)
	print("PLAIN '", tools.apply(tools.plan("Tidy", "gather")), "'")
	one.set_script(script)
	history.undo()
	print("KEPT ", one.get_script() == script, " ", script.reads)
	one.set_script(null)
	history.redo()
	history.undo()
	print("RETURNED ", one.position)

# Files that move together or not at all.
func _moves(history):
	var root = EditorInterface.get_edited_scene_root()
	var one = root.get_node("One")
	var held = tools.plan("Tidy", "rename")
	_write("res://thing.tres.uid", "uid://btools1thing")
	print("LATE '", tools.apply(held), "' ", have("thing.tres"), have("kept/thing.tres"))
	held = tools.plan("Tidy", "rename")
	for line in tools.shown(held): print("BOTH ", line)
	var version = history.get_version()
	var open = FileAccess.open("res://thing.tres.uid", FileAccess.READ)
	print("LOCKED '", tools.apply(held), "' ", have("thing.tres"), have("kept/thing.tres"), " ", history.get_version() == version)
	# A property and a move: neither stays when one file does not move.
	var mixed = {"why": "", "title": "Mixed", "chosen": null, "changes": [["set", one, "position", one.position, Vector2(7, 7)], ["move", "res://thing.tres", "res://kept/thing.tres"]]}
	mixed.moves = tools._expand([mixed.changes[1]]).rows
	version = history.get_version()
	print("MIXED '", tools.apply(mixed), "' ", one.position, " ", have("thing.tres"), have("kept/thing.tres"), " ", history.get_version() == version)
	open.close()
	# The first file moves, the second does not, and the first cannot go back.
	var kept = []
	tools.moved = func(row):
		kept.append(FileAccess.open(row[1], FileAccess.READ))
		kept.append(FileAccess.open("res://thing.tres.uid", FileAccess.READ))
	held = tools.plan("Tidy", "rename")
	print("STUCK '", tools.apply(held), "'")
	tools.moved = Callable()
	for file in kept:
		if file: file.close()
	DirAccess.rename_absolute("res://kept/thing.tres", "res://thing.tres")
	held = tools.plan("Tidy", "rename")
	version = history.get_version()
	print("WHOLE '", tools.apply(held), "' ", have("thing.tres.uid"), have("kept/thing.tres.uid"), " ", history.get_version() == version + 1)
	_write("res://thing.tres", "in the way")
	history.undo()
	print("BLOCKED ", have("thing.tres"), have("kept/thing.tres"), " ", ResourceUID.get_id_path(ResourceUID.text_to_id("uid://btools1thing")))
	DirAccess.remove_absolute("res://thing.tres")
	history.redo()
	history.undo()
	print("BACK ", have("thing.tres"), have("thing.tres.uid"), have("kept/thing.tres"), " ", ResourceUID.get_id_path(ResourceUID.text_to_id("uid://btools1thing")))
	OS.execute("cmd", ["/c", "mklink", "/J", ProjectSettings.globalize_path("res://linked").replace("/", "\\"), ProjectSettings.globalize_path("res://kept").replace("/", "\\")])
	print("LINKED ", DirAccess.dir_exists_absolute("res://linked"), " ", tools._expand([["move", "res://thing.tres", "res://linked/thing.tres"]]).why)
	DirAccess.remove_absolute("res://linked")
	print("CASED ", tools._expand([["move", "res://thing.tres", "res://Thing.tres"]]).why)
	print("TWICE OVER ", tools._expand([["move", "res://thing.tres", "res://kept/a.tres"], ["move", "res://thing.tres", "res://kept/b.tres"]]).why)
	print("SAME PLACE ", tools._expand([["move", "res://thing.tres", "res://kept/a.tres"], ["move", "res://top.tscn", "res://kept/a.tres"]]).why)
	print("SIDECAR ", tools._expand([["move", "res://thing.tres.uid", "res://kept/a.uid"]]).why)

func _write(path, text):
	var file = FileAccess.open(path, FileAccess.WRITE)
	file.store_string(text)
	file.close()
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
    // The document of the tool names what it moves, and is no user of it.
    let held = desk.fixture.authoring.snapshot();
    let held = held.map_err(|error| error.message())?;
    let text = visual::document::encode(&held).map_err(|_| "the document did not encode")?;
    assert!(text.contains("res://thing.tres"), "{text}");
    fs::write(project.join("own.fwdoc"), text)?;
    for (name, text) in [
        ("top.tscn", SCENE),
        ("thing.tres", THING),
        ("kept/keep.txt", ""),
        // The probe names the files it moves: the engine is not to count it.
        ("addons/probe/.gdignore", ""),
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
    let ended = loop {
        if let Some(status) = editor.try_wait()? {
            break Some(status);
        }
        if began.elapsed() >= Duration::from_secs(90) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if ended.is_none() {
        #[cfg(windows)]
        {
            let pid = editor.id().to_string();
            let _ended = Command::new("taskkill.exe")
                .args(["/PID", &pid, "/T", "/F"])
                .status();
        }
        drop(editor.kill());
        editor.wait()?;
    }
    let said = fs::read_to_string(&log)?;
    assert!(said.contains("PROBED"), "{said}");
    assert!(
        ended.is_some_and(|status| status.success()),
        "{ended:?}\n{said}"
    );
    expect(
        &said,
        &[
            "CLASS false",
            "OFFERED [[\"Tidy\", \"gather\"], [\"Tidy\", \"refuse\"], [\"Tidy\", \"rename\"]]",
            "CLASS true",
            "PLANS One · position: (1.0, 1.0) → (9.0, 4.0)",
            "PLANS Two · position: (2.0, 2.0) → (9.0, 4.0)",
            "STILL [(1.0, 1.0), (2.0, 2.0)]",
            "ROOT [\"Top · position: (0.0, 0.0) → (1.0, 1.0)\"]",
            "APPLY '' [(9.0, 4.0), (9.0, 4.0)]",
            "UNDO [(1.0, 1.0), (2.0, 2.0)]",
            "REDO [(9.0, 4.0), (9.0, 4.0)]",
            "OTHER 'The selection is not the one",
            "CHANGED 'One changed since",
            "SCRIPTED 'One has another script than the tool looked at",
            "again' 0",
            "PLAIN ''",
            "KEPT true 0",
            "RETURNED (5.0, 5.0)",
            "STOPPED The tool stopped (Failed)",
            "PLANS res://thing.tres → res://kept/thing.tres",
            "APPLY '' truefalse res://kept/thing.tres",
            "UNDO falsetrue",
            "TWICE 'The project has no file res://thing.tres'",
            "USED uses.tscn res://uses.tscn refers to res://thing.tres",
            "USED byid.gd res://byid.gd refers to res://thing.tres",
            "OUTGOING res://moving.gd has a relative reference to thing.tres",
            "UNMOVED truetrue false true",
            "OUTGOING CONTROLS PASS",
            "WRITTEN res://glow.gdshader has a relative reference to common.gdshaderinc",
            "WRITTEN res://close.tres has a relative reference to thing.tres",
            "WRITTEN res://glow.gdshader refers to res://common.gdshaderinc",
            "MODEL res://part.gltf has a relative reference to part data.bin",
            "MODEL res://shape.obj has a relative reference to shape.mtl",
            "MODEL res://shape.mtl has a relative reference to skin.png",
            "MODEL res://part.gltf refers to res://part data.bin",
            "EDITED 'res://absolute.gd has a relative reference to thing.tres",
            "truefalse true",
            "MOVED '' falsetrue",
            "Absolute was not undone. res://kept/absolute.gd has a relative reference to keep.txt",
            "STAYED falsetrue",
            "HOMED truefalse",
            "USED near.gd res://near.gd refers to res://thing.tres",
            "USED game.fwdoc res://game.fwdoc refers to res://thing.tres",
            "USED holder.res res://holder.res refers to res://thing.tres. Move it in the FileSystem dock",
            "SINCE 'res://uses.tscn refers to res://thing.tres",
            "updates what refers to it' truefalse",
            "FREE '' true",
            "Rename was not undone. res://uses.tscn refers to res://kept/thing.tres",
            "HELD falsetrue",
            "FREED truefalse",
            "LATE 'The files changed since the plan",
            "BOTH res://thing.tres.uid → res://kept/thing.tres.uid",
            "LOCKED 'Cannot move res://thing.tres.uid",
            "All completed moves were reversed.' truefalse true",
            "MIXED 'Cannot move res://thing.tres.uid",
            "reversed.' (5.0, 5.0) truefalse true",
            "STUCK 'Cannot move res://thing.tres.uid",
            "Recovery required; files preserved at:",
            "res://kept/thing.tres → res://thing.tres'",
            "WHOLE '' falsetrue true",
            "Rename was not undone. There is already res://thing.tres",
            "BLOCKED truetrue res://kept/thing.tres",
            "BACK truetruefalse res://thing.tres",
            "LINKED true Not a file Frameworks can move",
            "CASED Only the case differs",
            "TWICE OVER The plan moves res://thing.tres twice",
            "SAME PLACE Two files would be called res://kept/a.tres",
            "SIDECAR Move the primary resource",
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
    let told = refused.ok_or("the game has the editor")?;
    let refused = told.all().first().ok_or("nothing was said")?;
    assert_eq!(refused.reason.id(), "FC0027");
    let at = refused.origin.as_ref().and_then(node_of);
    assert_eq!(at, Some((body, stop)));
    let way: Vec<_> = refused.others.iter().filter_map(node_of).collect();
    assert_eq!(way, [(outer.graph, call)]);
    Ok(())
}

/// A document of one tool, whose body is what `write` puts after its entry.
fn tool(
    write: &dyn Fn(&mut Desk, GraphId, NodeId) -> Made<NodeId>,
) -> Made<(Desk, GraphId, NodeId)> {
    let mut desk = Desk::new(0x184)?;
    let settings = Settings {
        library: Some("Tidy".into()),
        tool: true,
        ..Settings::default()
    };
    desk.fixture.commit(&Refactor::Configure(settings))?;
    let body = desk.fixture.function("act", Vec::new(), Vec::new())?;
    let used = write(&mut desk, body.graph, body.entry)?;
    Ok((desk, body.graph, used))
}

/// The one node `kind`, run when the tool is, with a value for every input that
/// one can be written for.
fn after(desk: &mut Desk, graph: GraphId, entry: NodeId, node: NodeId) -> Made<NodeId> {
    let session = desk.fixture.authoring.session(graph).ok_or("no body")?;
    let held = session.graph().node(node).ok_or("no node")?;
    let runs = held.inputs().iter().any(|spec| spec.pin == Pin::Enter);
    let data: Vec<_> = held
        .inputs()
        .iter()
        .filter_map(|spec| match spec.ty {
            ValueType::Data(ty) if spec.pin != Pin::Target => Some((spec.pin, ty)),
            _ => None,
        })
        .collect();
    if runs {
        desk.chain(graph, &[entry, node])?;
    } else {
        // One that only answers is run by what uses its answer.
        let branch = desk.put(graph, Kind::Branch)?;
        let answer = desk.pin(graph, node, true, 0)?;
        desk.give(graph, answer, branch, 0)?;
        desk.chain(graph, &[entry, branch])?;
    }
    for (pin, ty) in data {
        // An object is given as none.
        let value = match ty {
            DataType::Object(of) => Literal::Null(of),
            _ => Literal::default_of(ty),
        };
        if !matches!(value, Literal::Absent(_)) {
            let value = desk.value(graph, value)?;
            desk.wire(graph, value, (node, pin))?;
        }
    }
    Ok(node)
}

/// A macro whose body calls `of`, entered by the pin given back with it, and
/// the node of the call.
fn running_in_a_macro(desk: &mut Desk, of: (&str, &str)) -> Made<((SymbolId, Pin), NodeId)> {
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
    let call = desk.uses(body, of, Usage::Call)?;
    let inputs = desk.node(body, |kind| kind == Kind::Inputs(used))?;
    let outputs = desk.node(body, |kind| kind == Kind::Outputs(used))?;
    desk.wire(body, (inputs, enter), (call, Pin::Enter))?;
    desk.wire(body, (call, Pin::Next), (outputs, leave))?;
    let text = desk.value(body, Literal::Text("res://".into()))?;
    let session = desk.fixture.authoring.session(body).ok_or("no body")?;
    let held = session.graph().node(call).ok_or("no node")?;
    let first = held
        .inputs()
        .iter()
        .find(|spec| spec.pin != Pin::Target && matches!(spec.ty, ValueType::Data(DataType::Text)));
    let first = first.ok_or("it takes no text")?.pin;
    desk.wire(body, text, (call, first))?;
    Ok(((used, enter), call))
}

#[test]
fn a_tool_that_would_change_something_at_once_is_refused_there() -> Outcome {
    let catalog = catalog::catalog()?;
    let compiled = |desk: &Desk| -> Made<_> {
        let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
        Ok(compile(&input.against(Some(&catalog))).map(|_| ()))
    };
    // What writes, runs a program or changes what every script reads.
    for of in [
        ("FileAccess", "open"),
        ("DirAccess", "rename_absolute"),
        ("ResourceSaver", "save"),
        ("OS", "execute"),
        ("ProjectSettings", "set_setting"),
        ("Engine", "set_max_fps"),
    ] {
        let (desk, graph, used) = tool(&|desk, graph, entry| {
            let call = desk.uses(graph, of, Usage::Call)?;
            after(desk, graph, entry, call)
        })?;
        let told = compiled(&desk)?.err().ok_or(of.1)?;
        let refused = told.all().first().ok_or("nothing was said")?;
        assert_eq!(refused.reason.id(), "FC0028", "{of:?} {refused:?}");
        let at = refused.origin.as_ref().and_then(node_of);
        assert_eq!(at, Some((graph, used)), "{of:?}");
    }
    let (desk, graph, used) = tool(&|desk, graph, entry| {
        let kept = desk.fixture.declare(&Refactor::CreateStructure)?;
        let fields = vec![port("gold", Literal::Integer(0))];
        desk.fixture
            .commit(&Refactor::SetFields { id: kept, fields })?;
        let save = desk.put(graph, Kind::Service(Service::Save, Some(kept)))?;
        let make = desk.put(graph, Kind::Make(kept))?;
        desk.fixed(graph, Literal::Integer(1), make, 0)?;
        let held = desk.fixture.authoring.session(graph).ok_or("no body")?;
        let inputs = held.graph().node(save).ok_or("no node")?.inputs();
        let inputs: Vec<_> = inputs.iter().map(|spec| (spec.pin, spec.ty)).collect();
        for (pin, ty) in inputs {
            let from = match ty {
                ValueType::Data(DataType::Struct(_)) => desk.pin(graph, make, true, 0)?,
                ValueType::Data(ty) => desk.value(graph, Literal::default_of(ty))?,
                _ => continue,
            };
            desk.wire(graph, from, (save, pin))?;
        }
        desk.chain(graph, &[entry, save])?;
        Ok(save)
    })?;
    let told = compiled(&desk)?.err().ok_or("a save was accepted")?;
    let refused = told.all().first().ok_or("nothing was said")?;
    assert_eq!(refused.reason.id(), "FC0028", "{refused:?}");
    assert_eq!(
        refused.origin.as_ref().and_then(node_of),
        Some((graph, used))
    );
    // Neither a function nor a macro hides it: it is refused where it is.
    let (desk, inner, used) = tool(&|desk, graph, entry| {
        let (held, body) = running_in_a_macro(desk, ("OS", "shell_open"))?;
        let inner = desk.fixture.function("inner", Vec::new(), Vec::new())?;
        let expand = desk.put(inner.graph, Kind::Expand(held.0))?;
        desk.wire(inner.graph, (inner.entry, Pin::Next), (expand, held.1))?;
        let call = desk.put(graph, Kind::Call(inner.id))?;
        desk.chain(graph, &[entry, call])?;
        Ok(body)
    })?;
    let told = compiled(&desk)?.err().ok_or("a macro hid it")?;
    let refused = told.all().first().ok_or("nothing was said")?;
    assert_eq!(refused.reason.id(), "FC0028", "{refused:?}");
    let at = refused.origin.as_ref().and_then(node_of);
    assert_eq!(at.map(|(_, node)| node), Some(used), "{inner:?}");
    // What only asks is admitted.
    for of in [
        ("FileAccess", "file_exists"),
        ("ProjectSettings", "has_setting"),
    ] {
        let (desk, ..) = tool(&|desk, graph, entry| {
            let call = desk.uses(graph, of, Usage::Call)?;
            after(desk, graph, entry, call)
        })?;
        assert_eq!(compiled(&desk)?.err(), None, "{of:?}");
    }
    Ok(())
}
