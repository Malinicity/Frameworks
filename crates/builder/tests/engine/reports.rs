//! A tool that validates a scene: it takes typed parameters and files of the project, says what
//! it finds in the rows of a report, which lead to what they are about, and changes nothing.

use crate::desk::Desk;
use crate::support::{Made, Outcome, port};
use crate::{TURN, catalog, launch, repository, store_of};
use builder::{Argument, Chosen, Profile, Request, preview};
use compiler::{Input, ParamKind, compile};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Refactor, Usage};
use visual::document::GraphId;
use visual::graph::{
    DataType, Element, Flow, Kind, Literal, Pin, Relation, Service, Severity, SymbolId,
};
use visual::semantic::Settings;

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"Low\" type=\"Node2D\" parent=\".\"]\nposition = Vector2(0, 1)\n\n[node name=\"High\" type=\"Node2D\" parent=\".\"]\nposition = Vector2(0, 2)\nz_index = 9\n";
const THEME: &str = "[gd_resource type=\"Theme\" format=3]\n\n[resource]\n";

/// Report `message` as `severity` about `asset`, and say what runs it.
fn row(
    desk: &mut Desk,
    graph: GraphId,
    severity: Severity,
    (asset, message): ((visual::graph::NodeId, Pin), (visual::graph::NodeId, Pin)),
) -> Made<visual::graph::NodeId> {
    let report = desk.put(graph, Kind::Service(Service::Report(severity), None))?;
    for (at, from) in [asset, message].into_iter().enumerate() {
        let to = desk.pin(graph, report, false, at)?;
        desk.wire(graph, from, to)?;
    }
    Ok(report)
}

/// `validate` checks the selected nodes: each with a `z_index` above `most` is an error about
/// the scene. It then says what it was given and warns.
fn document() -> Made<(Desk, SymbolId)> {
    let mut desk = Desk::new(0x184)?;
    let settings = Settings {
        library: Some("Check".into()),
        tool: true,
        ..Settings::default()
    };
    desk.fixture.commit(&Refactor::Configure(settings))?;
    let plane = desk.taken("Node2D")?;
    let theme = desk.taken("Theme")?;
    let inputs = vec![
        port("most", Literal::Integer(5)),
        port("note", Literal::Text("checked".into())),
        port("strict", Literal::Boolean(false)),
        port("look", Literal::Null(theme)),
        port(
            "kept",
            Literal::Stored {
                of: theme,
                uid: "".into(),
                path: "res://look.tres".into(),
            },
        ),
    ];
    let body = desk.fixture.function("validate", inputs, Vec::new())?;
    let graph = body.graph;
    let entry = |desk: &Desk, at: usize| desk.pin(graph, body.entry, true, at);
    let chosen = desk.put(graph, Kind::Service(Service::Selected, Some(plane)))?;
    let nodes = desk.pin(graph, chosen, true, 0)?;
    let of = DataType::List(Element::Object(plane));
    let each = desk.put(graph, Kind::Flow(Flow::Each(of)))?;
    desk.give(graph, nodes, each, 0)?;
    let node = desk.pin(graph, each, true, 0)?;
    let depth = desk.uses(graph, ("CanvasItem", "z_index"), Usage::Get)?;
    desk.wire(graph, node, (depth, Pin::Target))?;
    let above = desk.put(graph, Kind::Relate(Relation::Greater, DataType::Integer))?;
    let held = desk.pin(graph, depth, true, 0)?;
    desk.give(graph, held, above, 0)?;
    let most = entry(&desk, 0)?;
    desk.give(graph, most, above, 1)?;
    let wrong = desk.put(graph, Kind::Branch)?;
    let found = desk.pin(graph, above, true, 0)?;
    desk.wire(graph, found, (wrong, Pin::Condition))?;
    let nowhere = desk.value(graph, Literal::Text("".into()))?;
    let deep = desk.value(graph, Literal::Text("A node is too deep".into()))?;
    let error = row(&mut desk, graph, Severity::Error, (nowhere, deep))?;
    let look = entry(&desk, 3)?;
    let path = desk.uses(graph, ("Resource", "resource_path"), Usage::Get)?;
    desk.wire(graph, look, (path, Pin::Target))?;
    let path = desk.pin(graph, path, true, 0)?;
    let note = entry(&desk, 1)?;
    let info = row(&mut desk, graph, Severity::Info, (path, note))?;
    let said = desk.put(graph, Kind::Service(Service::Complain, None))?;
    desk.fixed(graph, Literal::Text("printed".into()), said, 0)?;
    desk.chain(graph, &[body.entry, chosen, each])?;
    desk.wire(graph, (each, Pin::Body), (wrong, Pin::Enter))?;
    desk.wire(graph, (wrong, Pin::True), (error, Pin::Enter))?;
    desk.wire(graph, (each, Pin::Completed), (info, Pin::Enter))?;
    desk.wire(graph, (info, Pin::Next), (said, Pin::Enter))?;
    Ok((desk, theme))
}

fn files(project: &Path) -> Made<Vec<(String, Vec<u8>)>> {
    let mut found = Vec::new();
    for name in ["level.tscn", "look.tres", "project.godot"] {
        found.push((name.into(), fs::read(project.join(name))?));
    }
    Ok(found)
}

#[test]
fn a_tool_validates_a_scene_with_what_it_is_given_and_changes_nothing() -> Outcome {
    let (desk, _) = document()?;
    let catalog = catalog::catalog()?;
    let input = Input::tools([&desk.fixture.authoring]).ok_or("no tools")??;
    let made = compile(&input.against(Some(&catalog)))?;
    let offered = made.offered.first().ok_or("nothing is offered")?;
    assert_eq!((&*offered.class, &*offered.function), ("Check", "validate"));
    let kept = ParamKind::Asset {
        class: "Theme".into(),
        stored: true,
    };
    let params: Vec<(&str, &ParamKind, &str)> = offered
        .params
        .iter()
        .map(|held| (&*held.name, &held.kind, &*held.default))
        .collect();
    let look = ParamKind::Asset {
        class: "Theme".into(),
        stored: false,
    };
    assert_eq!(
        params,
        [
            ("most", &ParamKind::Int, "5"),
            ("note", &ParamKind::Text, "checked"),
            ("strict", &ParamKind::Bool, "false"),
            ("look", &look, ""),
            ("kept", &kept, "res://look.tres"),
        ]
    );
    let project = repository().join("target/game-project-reports");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    for (name, text) in [
        ("project.godot", "config_version=5\n"),
        ("level.tscn", SCENE),
        ("look.tres", THEME),
    ] {
        fs::write(project.join(name), text)?;
    }
    let built = {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        store.build(&made, Profile::Debug, &AtomicBool::new(false))?
    };
    let state = repository().join("target/game-project-reports-state");
    let engine = launch::godot()?;
    let chosen = ["Low", "High"].map(|node| Chosen {
        node: node.into(),
        class: "Node2D".into(),
    });
    let run = |arguments: &[Argument]| {
        let request = Request {
            root: &state,
            engine: Some(&engine),
            project: &project,
            generation: &built.generation,
            class: "Check",
            function: "validate",
            arguments,
            scene: Some(("res://level.tscn", &chosen)),
            loads: &made.loads,
            cores: !made.cores.is_empty(),
        };
        preview(&request, &AtomicBool::new(false))
    };
    let written = [
        "5",
        "a \"quoted\"\tnote",
        "true",
        "res://look.tres",
        "res://look.tres",
    ];
    let arguments: Vec<Argument> = offered
        .params
        .iter()
        .zip(written)
        .map(|(param, text)| Argument::read(&param.kind, text))
        .collect::<Result<_, _>>()?;
    let before = files(&project)?;
    let proposal = run(&arguments)?;
    let rows: Vec<(Severity, Option<&str>, &str)> = proposal
        .reports
        .iter()
        .map(|row| {
            let message = row.message.split(" (site ").next();
            (
                row.severity,
                row.asset.as_deref(),
                message.map_or("", |held| held),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            // The row that names no file is about the scene that is looked at.
            (
                Severity::Error,
                Some("res://level.tscn"),
                "A node is too deep"
            ),
            (
                Severity::Info,
                Some("res://look.tres"),
                "a \"quoted\"\tnote"
            ),
            // An error the graph prints is a row too.
            (Severity::Error, Some("res://level.tscn"), "printed"),
        ]
    );
    assert!(proposal.is_empty() && proposal.sets.is_empty());
    assert_eq!(files(&project)?, before);
    // A file that is not of the class asked for, or is not there, runs nothing.
    let with = |path: &str| -> Made<Vec<Argument>> {
        let mut given = arguments.clone();
        let look = offered.params.get(3).ok_or("no parameter")?;
        *given.get_mut(3).ok_or("no argument")? = Argument::read(&look.kind, path)?;
        Ok(given)
    };
    let wrong = run(&with("res://level.tscn")?).map(drop);
    assert!(
        wrong
            .as_ref()
            .is_err_and(|why| why.to_string().contains("is not a Theme")),
        "{wrong:?}"
    );
    let gone = run(&with("res://gone.tres")?).map(drop);
    assert!(
        gone.as_ref().is_err_and(|why| why
            .to_string()
            .contains("res://gone.tres is not in the project")),
        "{gone:?}"
    );
    Ok(())
}
