//! A tool that adds, removes, renames and reparents the nodes of a scene: each is proposed,
//! nothing of the project changes, and what would leave the scene wrong is refused.

use crate::desk::Desk;
use crate::support::{Made, Outcome};
use crate::{TURN, catalog, launch, repository, store_of};
use builder::{Chosen, Profile, Proposal, Request, ToolError, preview};
use compiler::{Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Refactor, Usage};
use visual::document::GraphId;
use visual::graph::{
    Builtin, DataType, Element, Float, Flow, Kind, Literal, NodeId, Parts, Pin, Service, SymbolId,
};
use visual::semantic::Settings;

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"One\" type=\"Node2D\" parent=\".\"]\nposition = Vector2(1, 1)\n\n[node name=\"Rest\" type=\"Timer\" parent=\".\"]\n\n[node name=\"Link\" type=\"RemoteTransform2D\" parent=\".\"]\n";

/// A function that runs `body` for every chosen node of `class`, and the loop it does so in.
fn each(desk: &mut Desk, name: &str, class: SymbolId) -> Made<(GraphId, NodeId)> {
    let function = desk.fixture.function(name, Vec::new(), Vec::new())?;
    let graph = function.graph;
    let each = looped(desk, graph, class)?;
    desk.chain(graph, &[function.entry, each.0, each.1])?;
    Ok((graph, each.1))
}

/// The chosen nodes of `class` and the loop over them, not yet run.
fn looped(desk: &mut Desk, graph: GraphId, class: SymbolId) -> Made<(NodeId, NodeId)> {
    let chosen = desk.put(graph, Kind::Service(Service::Selected, Some(class)))?;
    let nodes = desk.pin(graph, chosen, true, 0)?;
    let of = DataType::List(Element::Object(class));
    let each = desk.put(graph, Kind::Flow(Flow::Each(of)))?;
    desk.give(graph, nodes, each, 0)?;
    Ok((chosen, each))
}

/// A call or a write of `member` of Node on what `target` gives.
fn on(
    desk: &mut Desk,
    graph: GraphId,
    (member, usage): (&str, Usage),
    target: NodeId,
) -> Made<NodeId> {
    let node = desk.uses(graph, ("Node", member), usage)?;
    let held = desk.pin(graph, target, true, 0)?;
    desk.wire(graph, held, (node, Pin::Target))?;
    Ok(node)
}

fn named(desk: &mut Desk, graph: GraphId, target: NodeId, name: &str) -> Made<NodeId> {
    let set = on(desk, graph, ("name", Usage::Set), target)?;
    let name = Literal::Builtin(Builtin::StringName, Parts::Text(name.into()));
    desk.fixed(graph, name, set, 0)?;
    Ok(set)
}

fn document() -> Made<Desk> {
    let mut desk = Desk::new(0x1a7)?;
    let settings = Settings {
        library: Some("Shape".into()),
        tool: true,
        ..Settings::default()
    };
    desk.fixture.commit(&Refactor::Configure(settings))?;
    let plane = desk.taken("Node2D")?;
    let timer = desk.taken("Timer")?;

    for (function, name) in [("build", Some("Made")), ("unnamed", None)] {
        let (graph, held) = each(&mut desk, function, plane)?;
        let made = desk.put(graph, Kind::Service(Service::Create, Some(plane)))?;
        let mut run = vec![made];
        if let Some(name) = name {
            run.push(named(&mut desk, graph, made, name)?);
        }
        let add = on(&mut desk, graph, ("add_child", Usage::Call), held)?;
        let child = desk.pin(graph, made, true, 0)?;
        desk.give(graph, child, add, 0)?;
        run.push(add);
        if name.is_some() {
            // What is set on a new node comes after it is added.
            let set = desk.uses(graph, ("Node2D", "position"), Usage::Set)?;
            let held = desk.pin(graph, made, true, 0)?;
            desk.wire(graph, held, (set, Pin::Target))?;
            let [Some(x), Some(y)] = [9.0, 4.0].map(Float::new) else {
                return Err("no number".into());
            };
            let spot = Parts::Reals([x, y].into());
            desk.fixed(graph, Literal::Builtin(Builtin::Vector2, spot), set, 0)?;
            run.push(set);
        }
        desk.wire(graph, (held, Pin::Body), (made, Pin::Enter))?;
        desk.chain(graph, &run)?;
    }
    let (graph, held) = each(&mut desk, "rename", plane)?;
    let set = named(&mut desk, graph, held, "Renamed")?;
    desk.wire(graph, (held, Pin::Body), (set, Pin::Enter))?;

    let (graph, held) = each(&mut desk, "remove", plane)?;
    let free = on(&mut desk, graph, ("queue_free", Usage::Call), held)?;
    desk.wire(graph, (held, Pin::Body), (free, Pin::Enter))?;

    for (function, keep) in [("gather", Some(false)), ("keep", None)] {
        let (graph, parents) = each(&mut desk, function, timer)?;
        let (chosen, held) = looped(&mut desk, graph, plane)?;
        desk.wire(graph, (parents, Pin::Body), (chosen, Pin::Enter))?;
        desk.chain(graph, &[chosen, held])?;
        let put = on(&mut desk, graph, ("reparent", Usage::Call), held)?;
        let parent = desk.pin(graph, parents, true, 0)?;
        desk.give(graph, parent, put, 0)?;
        if let Some(keep) = keep {
            desk.fixed(graph, Literal::Boolean(keep), put, 1)?;
        }
        desk.wire(graph, (held, Pin::Body), (put, Pin::Enter))?;
    }
    // A path written to a node, and then the Timer it may or may not name is renamed.
    let remote = desk.taken("RemoteTransform2D")?;
    for (function, to) in [("point", "../Rest"), ("aim", "../One")] {
        let (graph, links) = each(&mut desk, function, remote)?;
        let write = desk.uses(graph, ("RemoteTransform2D", "remote_path"), Usage::Set)?;
        let held = desk.pin(graph, links, true, 0)?;
        desk.wire(graph, held, (write, Pin::Target))?;
        let to = Literal::Builtin(Builtin::NodePath, Parts::Text(to.into()));
        desk.fixed(graph, to, write, 0)?;
        let (chosen, timers) = looped(&mut desk, graph, timer)?;
        let set = named(&mut desk, graph, timers, "Moved")?;
        desk.wire(graph, (timers, Pin::Body), (set, Pin::Enter))?;
        desk.wire(graph, (links, Pin::Body), (write, Pin::Enter))?;
        desk.chain(graph, &[write, chosen, timers])?;
    }
    Ok(desk)
}

fn after(proposal: &Proposal) -> Made<String> {
    let file = proposal.files.first().ok_or("nothing is saved")?;
    Ok(String::from_utf8(file.after.clone())?)
}

fn shown(proposal: &Proposal) -> Vec<String> {
    let row = |row: &builder::SetRow| {
        [
            &row.node,
            " ",
            &row.property,
            " ",
            &row.before,
            ">",
            &row.after,
        ]
        .concat()
    };
    proposal.sets.iter().map(row).collect()
}

#[test]
fn a_tool_proposes_nodes_added_removed_renamed_and_put_elsewhere() -> Outcome {
    let desk = document()?;
    let catalog = catalog::catalog()?;
    let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let project = repository().join("target/game-project-tool-nodes");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    let built = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        store_of(Profile::Debug)?.build(&made, Profile::Debug, &AtomicBool::new(false))?
    };
    let settings = "config_version=5\n\n[application]\n\nconfig/name=\"nodes\"\n";
    fs::write(project.join("project.godot"), settings)?;
    fs::write(project.join("top.tscn"), SCENE)?;
    let state = repository().join("target/game-project-tool-nodes-state");
    let engine = launch::godot()?;
    let run = |function: &str, node: &str| {
        let pick = |node: &str, class: &str| Chosen {
            node: node.into(),
            class: class.into(),
        };
        let mut chosen = vec![pick(node, "Node2D"), pick("Rest", "Timer")];
        if matches!(function, "point" | "aim") {
            chosen.push(pick("Link", "RemoteTransform2D"));
        }
        let request = Request {
            root: &state,
            engine: Some(&engine),
            project: &project,
            generation: &built.generation,
            class: "Shape",
            function,
            arguments: &[],
            scene: Some(("res://top.tscn", &chosen)),
            loads: &made.loads,
            cores: !made.cores.is_empty(),
        };
        preview(&request, &AtomicBool::new(false))
    };

    let added = run("build", "One")?;
    let position = "One/Made position Vector2(0, 0)>Vector2(9, 4)";
    assert_eq!(shown(&added), [position, "One/Made added >Node2D"]);
    let text = after(&added)?;
    assert!(
        text.contains("name=\"Made\" type=\"Node2D\" parent=\"One\""),
        "{text}"
    );

    let renamed = run("rename", "One")?;
    assert_eq!(shown(&renamed), ["One name One>Renamed"]);
    let text = after(&renamed)?;
    assert!(
        text.contains("name=\"Renamed\"") && !text.contains("name=\"One\""),
        "{text}"
    );

    let removed = run("remove", "One")?;
    assert_eq!(shown(&removed), ["One removed Node2D>"]);
    assert!(!after(&removed)?.contains("name=\"One\""));

    let put = run("gather", "One")?;
    assert_eq!(shown(&put), ["One parent .>Rest"]);
    let text = after(&put)?;
    assert!(
        text.contains("name=\"One\" type=\"Node2D\" parent=\"Rest\""),
        "{text}"
    );
    assert!(text.contains("position = Vector2(1, 1)"), "{text}");

    for (function, node, why) in [
        ("remove", ".", "root"),
        ("unnamed", "One", "cannot be called"),
        ("keep", "One", "Keep Global Transform"),
    ] {
        let made = run(function, node);
        let refused = matches!(&made, Err(ToolError::Failed(said)) if said.contains(why));
        assert!(refused, "{function}: {made:?}");
    }
    // A path written before its node is renamed would be saved naming nothing.
    let pointed = run("point", "One");
    let refused =
        matches!(&pointed, Err(ToolError::Failed(said)) if said.contains("lose its target"));
    assert!(refused, "{pointed:?}");
    let aimed = after(&run("aim", "One")?)?;
    assert!(
        aimed.contains("remote_path = NodePath(\"../One\")") && aimed.contains("name=\"Moved\""),
        "{aimed}"
    );
    // A preview changes nothing in the project.
    assert_eq!(fs::read(project.join("top.tscn"))?, SCENE.as_bytes());
    Ok(())
}
