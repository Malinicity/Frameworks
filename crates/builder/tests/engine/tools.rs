//! A tool of a project: it reads the chosen nodes and says what it would change, and the
//! application shows it before anything is written.

use crate::desk::Desk;
use crate::support::{Made, Outcome, port};
use crate::{TURN, catalog, launch, repository, store_of};
use builder::{Chosen, Profile, Request, install, preview};
use compiler::{Generated, Input, Origin, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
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
const POLISH: &str = "[gd_resource type=\"Resource\" format=3]\n\n[resource]\n";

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
    // What is loaded is looked at, and what is set on it is planned like the rest.
    let body = desk.fixture.function("polish", Vec::new(), Vec::new())?;
    let graph = body.graph;
    let resource = desk.taken("Resource")?;
    let load = desk.put(graph, Kind::Service(Service::Load, Some(resource)))?;
    let thing = Literal::Stored {
        of: resource,
        uid: "".into(),
        path: "res://polish.tres".into(),
    };
    desk.fixed(graph, thing, load, 0)?;
    let set = desk.uses(graph, ("Resource", "resource_name"), Usage::Set)?;
    let held = desk.pin(graph, load, true, 0)?;
    desk.wire(graph, held, (set, Pin::Target))?;
    desk.fixed(graph, Literal::Text("polished".into()), set, 0)?;
    desk.chain(graph, &[body.entry, load, set])?;
    Ok(desk)
}

#[test]
fn the_application_proposes_what_a_tool_would_change_without_changing_it() -> Outcome {
    let desk = document()?;
    let catalog = catalog::catalog()?;
    // Alone in the project: the game has nothing to build of it.
    let documents = [&desk.fixture.authoring];
    let input = Input::tools(documents).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let project = repository().join("target/game-project-tools");
    launch::clear(&project)?;
    fs::create_dir_all(project.join("kept"))?;
    let built = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        store.build(&made, Profile::Debug, &AtomicBool::new(false))?
    };
    // The document of the tool names what it moves, and is no user of it.
    let held = desk.fixture.authoring.snapshot();
    let held = held.map_err(|error| error.message())?;
    let text = visual::document::encode(&held).map_err(|_| "the document did not encode")?;
    assert!(text.contains("res://thing.tres"), "{text}");
    for (name, text) in [
        (
            "project.godot",
            // The autoload is not there. An engine that started the project would say so, and
            // a preview that hears an error is refused: none of the runs below starts it.
            "config_version=5\n\n[application]\n\nconfig/name=\"tools\"\n\n[autoload]\n\nWitness=\"*res://witness.tscn\"\n",
        ),
        ("own.fwdoc", &text),
        ("top.tscn", SCENE),
        ("thing.tres", THING),
        ("polish.tres", POLISH),
        ("kept/keep.txt", ""),
    ] {
        fs::write(project.join(name), text)?;
    }
    let state = repository().join("target/game-project-tools-state");
    let cancel = AtomicBool::new(false);
    let engine = launch::godot()?;
    let run = |function: &str, chosen: Option<&[Chosen]>| {
        let request = Request {
            root: &state,
            engine: Some(&engine),
            project: &project,
            generation: &built.generation,
            class: "Tidy",
            function,
            arguments: &[],
            scene: chosen.map(|chosen| ("res://top.tscn", chosen)),
            loads: &made.loads,
            cores: !made.cores.is_empty(),
        };
        preview(&request, &cancel)
    };
    let pick = |name: &str| Chosen {
        node: name.into(),
        class: "Node2D".into(),
    };
    let before = fs::read(project.join("top.tscn"))?;
    let chosen = [pick("One"), pick("Two")];
    let proposal = run("gather", Some(&chosen))?;
    let shown: Vec<String> = proposal
        .sets
        .iter()
        .map(|row| {
            [
                &row.node,
                " · ",
                &row.property,
                ": ",
                &row.before,
                " → ",
                &row.after,
            ]
            .concat()
        })
        .collect();
    assert_eq!(
        shown,
        [
            "One · position: Vector2(1, 1) → Vector2(9, 4)",
            "Two · position: Vector2(2, 2) → Vector2(9, 4)"
        ]
    );
    // A preview changes nothing in the project.
    assert_eq!(fs::read(project.join("top.tscn"))?, before);
    let file = proposal.files.first().ok_or("no file")?;
    assert_eq!((proposal.files.len(), file.path.as_str()), (1, "top.tscn"));
    assert_eq!(file.before, before);
    let after = String::from_utf8(file.after.clone())?;
    assert!(after.matches("Vector2(9, 4)").count() == 2, "{after}");
    // Asking again gives the same proposal.
    assert_eq!(run("gather", Some(&chosen))?, proposal);
    // What is not chosen is not planned: an empty choice is a choice.
    assert!(run("gather", Some(&[]))?.is_empty());
    // Without a scene the selection is missing, which is not the same as empty.
    let missing = run("gather", None)
        .err()
        .ok_or("it ran without a context")?;
    assert!(
        missing.to_string().contains("no scene was chosen"),
        "{missing}"
    );
    // A tool that fails after it planned proposes nothing.
    let failed = run("refuse", Some(&chosen))
        .err()
        .ok_or("a failed tool proposed")?;
    assert!(
        failed.to_string().contains("The tool stopped (Failed)"),
        "{failed}"
    );
    // A node that is not where it was seen, or not what it was seen to be.
    let wrong = [Chosen {
        node: "One".into(),
        class: "Node3D".into(),
    }];
    assert!(run("gather", Some(&wrong)).is_err());
    let gone = [pick("Nowhere")];
    assert!(run("gather", Some(&gone)).is_err());
    // A move needs no scene, and names every file that goes with it.
    let moved = run("rename", None)?;
    let rows: Vec<(&str, &str)> = moved
        .moves
        .iter()
        .map(|row| (row.from.as_str(), row.to.as_str()))
        .collect();
    assert_eq!(rows, [("thing.tres", "kept/thing.tres")]);
    assert!(moved.files.is_empty());
    assert!(project.join("thing.tres").is_file() && !project.join("kept/thing.tres").exists());
    // Loading changes nothing by itself.
    let polished = run("polish", None)?;
    let rows: Vec<(&str, &str)> = polished
        .sets
        .iter()
        .map(|row| (row.property.as_str(), row.after.as_str()))
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(polished.files.len(), 1);
    let thing = polished.files.first().ok_or("no file")?;
    assert_eq!(thing.path, "polish.tres");
    let after = String::from_utf8(thing.after.clone())?;
    assert!(after.contains("resource_name = \"polished\""), "{after}");
    assert_eq!(fs::read(project.join("polish.tres"))?, POLISH.as_bytes());
    // The game of a project that only has tools has nothing in it.
    let game = compile(&Input::project(documents)?.against(Some(&catalog)))?;
    assert!(game.api.is_empty() && !game.tools);
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    store_of(Profile::Debug)?.build(&game, Profile::Debug, &AtomicBool::new(false))?;
    Ok(())
}

/// What `gather` would write of `top.tscn` when `One` is chosen, in a project of `files`, with
/// the library of `game` installed when there is one.
fn gathered(name: &str, files: &[(&str, &str)], game: Option<&Generated>) -> Made<String> {
    let desk = document()?;
    let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog::catalog()?)))?;
    let project = repository().join(["target/game-project-tools-", name].concat());
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    let built = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        if let Some(game) = game {
            let game = store.build(game, Profile::Debug, &AtomicBool::new(false))?;
            install(&game.generation, &project)?;
        }
        store.build(&made, Profile::Debug, &AtomicBool::new(false))?
    };
    let settings = "config_version=5\n\n[application]\n\nconfig/name=\"tools\"\n";
    for (file, text) in [("project.godot", settings)].iter().chain(files) {
        fs::write(project.join(file), text)?;
    }
    let chosen = [Chosen {
        node: "One".into(),
        class: "Node2D".into(),
    }];
    let engine = launch::godot()?;
    let request = Request {
        root: &repository().join(["target/game-project-tools-", name, "-state"].concat()),
        engine: Some(&engine),
        project: &project,
        generation: &built.generation,
        class: "Tidy",
        function: "gather",
        arguments: &[],
        scene: Some(("res://top.tscn", &chosen)),
        loads: &made.loads,
        cores: !made.cores.is_empty(),
    };
    let proposal = preview(&request, &AtomicBool::new(false))?;
    assert_eq!((proposal.sets.len(), proposal.files.len()), (1, 1));
    let file = proposal.files.first().ok_or("no file")?;
    Ok(String::from_utf8(file.after.clone())?)
}

/// The root of the scene is of a class only the game's library gives, which is loaded beside the
/// library of the tools, as an editor has the classes of its game.
#[test]
fn a_tool_looks_at_a_scene_of_a_class_of_the_game() -> Outcome {
    let mut game = Desk::new(0x184)?;
    game.class("Marker", "Node2D")?;
    let input = Input::project([&game.fixture.authoring])?;
    let game = compile(&input.against(Some(&catalog::catalog()?)))?;
    let scene = SCENE.replace(
        "name=\"Top\" type=\"Node2D\"",
        "name=\"Top\" type=\"Marker\"",
    );
    let after = gathered("class", &[("top.tscn", &scene)], Some(&game))?;
    assert!(after.contains("type=\"Marker\""), "{after}");
    Ok(())
}

/// A node the scene instances holds the default of its class where the instanced scene does not:
/// saving the scene keeps that.
#[test]
fn a_tool_keeps_a_value_set_back_to_its_default_in_an_instanced_scene() -> Outcome {
    let part =
        "[gd_scene format=3]\n\n[node name=\"Part\" type=\"Node2D\"]\nposition = Vector2(5, 5)\n";
    let scene = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://part.tscn\" id=\"1\"]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"One\" type=\"Node2D\" parent=\".\"]\nposition = Vector2(1, 1)\n\n[node name=\"Part\" parent=\".\" instance=ExtResource(\"1\")]\nposition = Vector2(0, 0)\n";
    let after = gathered(
        "instance",
        &[("top.tscn", scene), ("part.tscn", part)],
        None,
    )?;
    assert!(after.contains("position = Vector2(0, 0)"), "{after}");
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

/// Checking the class of what was chosen names the game support, though
/// nothing else in the tool does.
#[test]
fn a_tool_that_only_reads_the_selection_imports_what_its_check_names() -> Outcome {
    let (desk, ..) = tool(&|desk, graph, entry| {
        let class = desk.taken("Node2D")?;
        let node = desk.put(graph, Kind::Service(Service::Selected, Some(class)))?;
        after(desk, graph, entry, node)
    })?;
    let catalog = catalog::catalog()?;
    let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let file = made
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs");
    let text = &file.ok_or("no functions")?.text;
    assert!(text.contains("support::is::<"), "{text}");
    assert!(text.contains("use crate::support;"), "{text}");
    Ok(())
}
