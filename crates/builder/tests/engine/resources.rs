//! What a tool changes in resources held inside other files, and what a move leaves alone.

use crate::desk::Desk;
use crate::support::{Made, Outcome};
use crate::{TURN, catalog, launch, repository, store_of};
use builder::{Chosen, Profile, Proposal, Request, expand, preview};
use compiler::{Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Refactor, Usage};
use visual::document::GraphId;
use visual::graph::{DataType, Element, Flow, Kind, Literal, NodeId, Pin, Service, SymbolId};
use visual::semantic::Settings;

const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Material\" path=\"res://mat.tres\" id=\"1\"]\n\n[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_s\"]\nrender_priority = 1\n\n[node name=\"Top\" type=\"Node3D\"]\n\n[node name=\"Shared\" type=\"MeshInstance3D\" parent=\".\"]\nmaterial_override = ExtResource(\"1\")\n\n[node name=\"Own\" type=\"MeshInstance3D\" parent=\".\" groups=[\"kept\"]]\nvisible = false\nmaterial_override = SubResource(\"StandardMaterial3D_s\")\n\n[node name=\"Watch\" type=\"Timer\" parent=\".\"]\n\n[connection signal=\"timeout\" from=\"Watch\" to=\"Watch\" method=\"start\"]\n";
const MATERIAL: &str = "[gd_resource type=\"StandardMaterial3D\" format=3 uid=\"uid://bmat1parent\"]\n\n[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_b\"]\nrender_priority = 3\n\n[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_a\"]\nrender_priority = 2\nnext_pass = SubResource(\"StandardMaterial3D_b\")\n\n[resource]\nrender_priority = 1\nnext_pass = SubResource(\"StandardMaterial3D_a\")\n";

fn tool_document(seed: u128) -> Made<Desk> {
    let mut desk = Desk::new(seed)?;
    let settings = Settings {
        library: Some("Paint".into()),
        tool: true,
        ..Settings::default()
    };
    desk.fixture.commit(&Refactor::Configure(settings))?;
    Ok(desk)
}

/// The material `depth` passes below the one of the node `each` holds.
fn pass(desk: &mut Desk, graph: GraphId, each: NodeId, depth: usize) -> Made<(NodeId, Pin)> {
    let get = desk.uses(
        graph,
        ("GeometryInstance3D", "material_override"),
        Usage::Get,
    )?;
    let node = desk.pin(graph, each, true, 0)?;
    desk.wire(graph, node, (get, Pin::Target))?;
    let mut held = desk.pin(graph, get, true, 0)?;
    for _ in 0..depth {
        let next = desk.uses(graph, ("Material", "next_pass"), Usage::Get)?;
        desk.wire(graph, held, (next, Pin::Target))?;
        held = desk.pin(graph, next, true, 0)?;
    }
    Ok(held)
}

/// A function that gives the passes at `depths` of every chosen mesh the priority 5, in order.
fn painting(desk: &mut Desk, mesh: SymbolId, name: &str, depths: &[usize]) -> Outcome {
    let body = desk.fixture.function(name, Vec::new(), Vec::new())?;
    let graph = body.graph;
    let chosen = desk.put(graph, Kind::Service(Service::Selected, Some(mesh)))?;
    let nodes = desk.pin(graph, chosen, true, 0)?;
    let of = DataType::List(Element::Object(mesh));
    let each = desk.put(graph, Kind::Flow(Flow::Each(of)))?;
    desk.give(graph, nodes, each, 0)?;
    desk.chain(graph, &[body.entry, chosen, each])?;
    let mut last = (each, Pin::Body);
    for depth in depths {
        let target = pass(desk, graph, each, *depth)?;
        let set = desk.uses(graph, ("Material", "render_priority"), Usage::Set)?;
        desk.wire(graph, target, (set, Pin::Target))?;
        desk.fixed(graph, Literal::Integer(5), set, 0)?;
        desk.wire(graph, last, (set, Pin::Enter))?;
        last = (set, Pin::Next);
    }
    Ok(())
}

fn text_of(proposal: &Proposal, path: &str) -> Made<String> {
    let file = proposal.files.iter().find(|held| held.path == path);
    Ok(String::from_utf8(file.ok_or("not saved")?.after.clone())?)
}

#[test]
fn a_resource_inside_a_file_is_saved_with_the_whole_that_owns_it() -> Outcome {
    let mut desk = tool_document(0x190)?;
    let mesh = desk.taken("MeshInstance3D")?;
    painting(&mut desk, mesh, "child_first", &[2, 0])?;
    painting(&mut desk, mesh, "root_first", &[0, 2])?;
    painting(&mut desk, mesh, "own", &[0])?;
    let catalog = catalog::catalog()?;
    let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let project = repository().join("target/game-project-resources");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    let built = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        store_of(Profile::Debug)?.build(&made, Profile::Debug, &AtomicBool::new(false))?
    };
    let settings = "config_version=5\n\n[application]\n\nconfig/name=\"resources\"\n";
    for (name, text) in [
        ("project.godot", settings),
        ("top.tscn", SCENE),
        ("mat.tres", MATERIAL),
    ] {
        fs::write(project.join(name), text)?;
    }
    let state = repository().join("target/game-project-resources-state");
    let engine = launch::godot()?;
    let run = |function: &str, node: &str| {
        let chosen = [Chosen {
            node: node.into(),
            class: "MeshInstance3D".into(),
        }];
        let request = Request {
            root: &state,
            engine: Some(&engine),
            project: &project,
            generation: &built.generation,
            class: "Paint",
            function,
            arguments: &[],
            scene: Some(("res://top.tscn", &chosen)),
            loads: &made.loads,
            cores: !made.cores.is_empty(),
        };
        preview(&request, &AtomicBool::new(false))
    };
    let mut semantics = Vec::new();
    for function in ["child_first", "root_first"] {
        let proposal = run(function, "Shared")?;
        assert_eq!(proposal.files.len(), 1, "{function}");
        let after = text_of(&proposal, "mat.tres")?;
        for part in [
            "uid=\"uid://bmat1parent\"",
            "id=\"StandardMaterial3D_a\"",
            "id=\"StandardMaterial3D_b\"",
            "next_pass = SubResource(\"StandardMaterial3D_a\")",
            "next_pass = SubResource(\"StandardMaterial3D_b\")",
            "render_priority = 2",
        ] {
            assert!(after.contains(part), "{function}: {part}\n{after}");
        }
        assert_eq!(after.matches("render_priority = 5").count(), 2, "{after}");
        assert_eq!(
            proposal.files.first().map(|held| held.before.as_slice()),
            Some(MATERIAL.as_bytes())
        );
        semantics.push(after);
    }
    assert_eq!(semantics.first(), semantics.last());
    let proposal = run("own", "Own")?;
    let after = text_of(&proposal, "top.tscn")?;
    for part in [
        "groups=[\"kept\"]",
        "visible = false",
        "[connection signal=\"timeout\" from=\"Watch\" to=\"Watch\" method=\"start\"]",
        "render_priority = 5",
        "material_override = ExtResource(\"1\")",
    ] {
        assert!(after.contains(part), "{part}\n{after}");
    }
    // Another process reads what was proposed, and finds it there.
    fs::write(project.join("top.tscn"), &after)?;
    let again = run("own", "Own")?;
    let before: Vec<&str> = again.sets.iter().map(|row| row.before.as_str()).collect();
    assert_eq!(before, ["5"]);
    Ok(())
}

/// One white pixel.
const PIXEL: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\x0aIDATx\x9cc\0\x01\0\0\x05\0\x01\x0d\x0a\x2d\xb4\0\0\0\0IEND\xae\x42\x60\x82";
/// A triangle whose material takes its colour from `tex/named.png`.
const MODEL: &str = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],"materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],"textures":[{"source":0}],"images":[{"uri":"tex/named.png"}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}],"bufferViews":[{"buffer":0,"byteLength":36}],"buffers":[{"byteLength":36}]}"#;

fn glb(json: &str) -> Made<Vec<u8>> {
    let mut text = json.as_bytes().to_vec();
    text.resize(text.len().next_multiple_of(4), b' ');
    let corners: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let data: Vec<u8> = corners.iter().flat_map(|held| held.to_le_bytes()).collect();
    let length = |held: usize| u32::try_from(held).map(u32::to_le_bytes);
    let mut out = b"glTF".to_vec();
    out.extend(2_u32.to_le_bytes());
    out.extend(length(12 + 8 + text.len() + 8 + data.len())?);
    for (kind, chunk) in [(b"JSON", &text), (b"BIN\0", &data)] {
        out.extend(length(chunk.len())?);
        out.extend(kind);
        out.extend(chunk);
    }
    Ok(out)
}

#[test]
fn a_model_keeps_only_what_the_engine_says_it_names() -> Outcome {
    let mut desk = tool_document(0x192)?;
    for (function, name) in [("take_named", "named"), ("take_free", "free")] {
        let body = desk.fixture.function(function, Vec::new(), Vec::new())?;
        let rename = desk.put(body.graph, Kind::Service(Service::Rename, None))?;
        for (at, folder) in ["res://models/tex/", "res://kept/"].iter().enumerate() {
            let path = [folder, name, ".png"].concat();
            desk.fixed(body.graph, Literal::Text(path.into()), rename, at)?;
        }
        desk.chain(body.graph, &[body.entry, rename])?;
    }
    let catalog = catalog::catalog()?;
    let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let built = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        store_of(Profile::Debug)?.build(&made, Profile::Debug, &AtomicBool::new(false))?
    };
    let project = repository().join("target/builder-tool-moves-model");
    launch::clear(&project)?;
    fs::create_dir_all(project.join("models/tex"))?;
    fs::create_dir_all(project.join("kept"))?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    fs::write(project.join("models/model.glb"), glb(MODEL)?)?;
    for name in ["named", "free"] {
        let path = project.join(["models/tex/", name, ".png"].concat());
        fs::write(path, PIXEL)?;
    }
    let engine = launch::godot()?;
    let mut import = std::process::Command::new(&engine);
    import.args(["--headless", "--import", "--path"]);
    assert!(import.arg(&project).output()?.status.success());
    let state = repository().join("target/builder-tool-moves-model-state");
    let run = |function: &str| {
        let request = Request {
            root: &state,
            engine: Some(&engine),
            project: &project,
            generation: &built.generation,
            class: "Paint",
            function,
            arguments: &[],
            scene: None,
            loads: &made.loads,
            cores: !made.cores.is_empty(),
        };
        preview(&request, &AtomicBool::new(false))
    };
    let named = run("take_named").map_err(|why| why.to_string());
    assert!(
        named.as_ref().is_err_and(
            |why| why.contains("res://models/model.glb refers to res://models/tex/named.png")
        ),
        "{named:?}"
    );
    let free = run("take_free")?;
    assert!(free.moves.iter().any(|row| row.to == "kept/free.png"));
    // A model that is no longer the one that was imported cannot be answered for.
    let changed = MODEL.replace("tex/named.png", "tex/free.png");
    fs::write(project.join("models/model.glb"), glb(&changed)?)?;
    let stale = run("take_free").map_err(|why| why.to_string());
    assert!(
        stale
            .as_ref()
            .is_err_and(|why| why.contains("res://models/model.glb is binary")),
        "{stale:?}"
    );
    Ok(())
}

#[test]
fn a_tool_that_moves_a_file_and_also_reads_it_keeps_it() -> Outcome {
    let project = repository().join("target/builder-tool-moves-and-reads");
    launch::clear(&project)?;
    fs::create_dir_all(project.join("kept"))?;
    fs::write(project.join("thing.tres"), "[gd_resource format=3]\n")?;
    let written = |reads: bool| -> Made<()> {
        let mut desk = tool_document(0x191)?;
        let body = desk.fixture.function("rename", Vec::new(), Vec::new())?;
        let rename = desk.put(body.graph, Kind::Service(Service::Rename, None))?;
        for (at, path) in ["res://thing.tres", "res://kept/thing.tres"]
            .iter()
            .enumerate()
        {
            desk.fixed(body.graph, Literal::Text((*path).into()), rename, at)?;
        }
        desk.chain(body.graph, &[body.entry, rename])?;
        if reads {
            let asks = desk.uses(body.graph, ("FileAccess", "file_exists"), Usage::Call)?;
            desk.fixed(
                body.graph,
                Literal::Text("res://thing.tres".into()),
                asks,
                0,
            )?;
        }
        let held = desk.fixture.authoring.snapshot();
        let held = held.map_err(|error| error.message())?;
        let text = visual::document::encode(&held).map_err(|_| "did not encode")?;
        fs::write(project.join("own.fwdoc"), text)?;
        Ok(())
    };
    let pairs = [(
        String::from("res://thing.tres"),
        String::from("res://kept/thing.tres"),
    )];
    written(false)?;
    assert!(expand(&project, &pairs, &AtomicBool::new(false)).is_ok());
    written(true)?;
    let refused = expand(&project, &pairs, &AtomicBool::new(false));
    assert!(refused.is_err_and(|why| why.contains("res://own.fwdoc refers to")));
    Ok(())
}

const KEPT_SCENE: &str = "[gd_scene format=3 uid=\"uid://bkeep1scene\"]\n\n[ext_resource type=\"Material\" uid=\"uid://bkeep1mat\" path=\"res://mat.tres\" id=\"1\"]\n[sub_resource type=\"StandardMaterial3D\" id=\"StandardMaterial3D_s\"]\nrender_priority = 1\n\n[node name=\"Top\" type=\"Node3D\"]\n\n[node name=\"Shared\" type=\"MeshInstance3D\" parent=\".\"]\nmaterial_override = ExtResource(\"1\")\n\n[node name=\"Own\" type=\"MeshInstance3D\" parent=\".\"]\nmaterial_override = SubResource(\"StandardMaterial3D_s\")\n";
const KEPT_MATERIAL: &str = "[gd_resource type=\"StandardMaterial3D\" format=3 uid=\"uid://bkeep1mat\"]\n\n[ext_resource type=\"Material\" uid=\"uid://bkeep1base\" path=\"res://base.tres\" id=\"1\"]\n\n[resource]\nrender_priority = 1\nnext_pass = ExtResource(\"1\")\n";
const KEPT_BASE: &str =
    "[gd_resource type=\"StandardMaterial3D\" format=3 uid=\"uid://bkeep1base\"]\n\n[resource]\n";

#[test]
fn what_a_tool_saves_keeps_every_unique_id() -> Outcome {
    let mut desk = tool_document(0x193)?;
    let mesh = desk.taken("MeshInstance3D")?;
    painting(&mut desk, mesh, "own", &[0])?;
    let catalog = catalog::catalog()?;
    let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let project = repository().join("target/game-project-kept-ids");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    let built = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        store_of(Profile::Debug)?.build(&made, Profile::Debug, &AtomicBool::new(false))?
    };
    let settings = "config_version=5\n\n[application]\n\nconfig/name=\"kept\"\n";
    for (name, text) in [
        ("project.godot", settings),
        ("top.tscn", KEPT_SCENE),
        ("mat.tres", KEPT_MATERIAL),
        ("base.tres", KEPT_BASE),
    ] {
        fs::write(project.join(name), text)?;
    }
    let state = repository().join("target/game-project-kept-ids-state");
    let engine = launch::godot()?;
    let run = |node: &str| {
        let chosen = [Chosen {
            node: node.into(),
            class: "MeshInstance3D".into(),
        }];
        let request = Request {
            root: &state,
            engine: Some(&engine),
            project: &project,
            generation: &built.generation,
            class: "Paint",
            function: "own",
            arguments: &[],
            scene: Some(("res://top.tscn", &chosen)),
            loads: &made.loads,
            cores: !made.cores.is_empty(),
        };
        preview(&request, &AtomicBool::new(false))
    };
    // The scene's own id and that of what it names; then the same of a resource it shares.
    let mut lost = Vec::new();
    for (node, path, kept) in [
        ("Own", "top.tscn", ["bkeep1scene", "bkeep1mat"]),
        ("Shared", "mat.tres", ["bkeep1mat", "bkeep1base"]),
    ] {
        let after = text_of(&run(node)?, path)?;
        for uid in kept {
            if !after.contains(&["uid=\"uid://", uid, "\""].concat()) {
                lost.push([path, " lost ", uid, "\n", &after].concat());
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
    Ok(())
}
