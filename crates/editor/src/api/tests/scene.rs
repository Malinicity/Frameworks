//! Scenes over the interface: what is read without the engine, what the engine is asked,
//! what is written only from the revision and the proposal that were seen, and what is
//! taken back.

use super::super::access::{Permission, Permissions, Toolchain, Workspace};
use super::{Outcome, refused};
use crate::storage::tests::Scratch;
use builder::{Json, PropertyValue, SceneEdit, parse_json};
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

type Made<T> = Result<T, Box<dyn Error>>;

const MAIN: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Node2D\"]\n\n[node name=\"A\" type=\"Node2D\" parent=\".\"]\n";

fn request(verb: &str, params: &str) -> String {
    [
        r#"{"version":1,"id":"s","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat()
}

pub(super) fn done(workspace: &Workspace, verb: &str, params: &str) -> Made<Json> {
    let response = super::super::answer(workspace, request(verb, params).as_bytes());
    let written = response.write(workspace.limits().response).text;
    let held = parse_json(&written).ok_or("not JSON")?;
    let result = held.get("receipt").and_then(|held| held.get("result"));
    Ok(result.ok_or(written.clone())?.clone())
}

pub(super) fn code(workspace: &Workspace, verb: &str, params: &str) -> Option<String> {
    refused(workspace, &request(verb, params))
}

pub(super) fn said<'a>(held: &'a Json, name: &str) -> Made<&'a str> {
    let found = held.get(name).and_then(Json::text);
    Ok(found.ok_or_else(|| [name, " is not said"].concat())?)
}

pub(super) fn written(held: &Json, name: &str) -> Made<String> {
    let found = held.get(name).and_then(Json::write);
    Ok(found.ok_or_else(|| [name, " is not said"].concat())?)
}

pub(super) fn flag(held: &Json, name: &str) -> Option<bool> {
    held.get(name).and_then(Json::boolean)
}

/// A `compose_scene` request of `main.tscn` with `rest` after its edits.
pub(super) fn composing(revision: &str, edits: &str, rest: &str) -> String {
    [
        r#"{"scene":"res://main.tscn","revision":"#,
        revision,
        r#","edits":"#,
        edits,
        rest,
        "}",
    ]
    .concat()
}

/// The project is in a folder of its own, beside that of the state, as for a user.
pub(super) fn game(scratch: &Scratch) -> PathBuf {
    scratch.file("game")
}

pub(super) fn project() -> Made<Scratch> {
    let scratch = Scratch::new()?;
    let game = game(&scratch);
    fs::create_dir_all(game.join("addons"))?;
    fs::write(game.join("project.godot"), "config_version=5\n")?;
    fs::write(game.join("main.tscn"), MAIN)?;
    fs::write(game.join("addons").join("theirs.tscn"), MAIN)?;
    Ok(scratch)
}

pub(super) fn open(scratch: &Scratch, given: &[Permission]) -> Made<Workspace> {
    // Every session of the command line reads.
    let given = [&[Permission::Read], given].concat();
    let workspace = Workspace::open(&game(scratch), Permissions::of(&given));
    Ok(workspace.map_err(|refused| refused.message)?)
}

pub(super) fn session(scratch: &Scratch, given: &[Permission], trust: bool) -> Made<Workspace> {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        trust,
        preferences: Some(scratch.file("preferences.txt")),
        state: Some(scratch.file("state")),
        ..Toolchain::default()
    };
    Ok(open(scratch, given)?.with(toolchain))
}

#[test]
fn a_scene_is_described_without_the_engine() -> Outcome {
    let scratch = project()?;
    let reading = open(&scratch, &[])?;
    let held = done(&reading, "inspect_scene", r#"{"scene":"res://main.tscn"}"#)?;
    let nodes = held.get("nodes").ok_or("no nodes")?.list();
    let paths: Vec<_> = nodes
        .iter()
        .filter_map(|node| node.get("path")?.text())
        .collect();
    assert_eq!(paths, [".", "A"]);
    let classes: Vec<_> = nodes
        .iter()
        .filter_map(|node| node.get("class")?.text())
        .collect();
    assert_eq!(classes, ["Node2D", "Node2D"]);
    assert_eq!(flag(&held, "editable"), Some(true));
    assert!(held.get("revision").is_some());
    let theirs = r#"{"scene":"res://addons/theirs.tscn"}"#;
    let held = done(&reading, "inspect_scene", theirs)?;
    assert_eq!(flag(&held, "editable"), Some(false));
    let page = r#"{"scene":"res://main.tscn","offset":1,"limit":1}"#;
    let held = done(&reading, "inspect_scene", page)?;
    assert_eq!(held.get("nodes").map(|held| held.list().len()), Some(1));
    for (params, why) in [
        (r#"{"scene":"res://none.tscn"}"#, "not_found"),
        (r#"{"scene":"main.tscn"}"#, "outside_project"),
        (r#"{"scene":"res://../main.tscn"}"#, "outside_project"),
        (r#"{"scene":"res://project.godot"}"#, "malformed_request"),
        // The properties of a node are asked of the engine, which runs code.
        (
            r#"{"scene":"res://main.tscn","node":"A"}"#,
            "permission_denied",
        ),
    ] {
        let found = code(&reading, "inspect_scene", params);
        assert_eq!(found.as_deref(), Some(why), "{params}");
    }
    Ok(())
}

#[test]
fn a_scene_is_composed_from_what_was_seen_and_taken_back() -> Outcome {
    let scratch = project()?;
    let scene = game(&scratch).join("main.tscn");
    let both = [Permission::Edit, Permission::Execute];
    let editing = session(&scratch, &both, true)?;
    let held = done(&editing, "inspect_scene", r#"{"scene":"res://main.tscn"}"#)?;
    let first = written(&held, "revision")?;
    let edits = r#"[{"op":"add_node","parent":".","name":"B","class":"Node2D"},
        {"op":"set_property","node":"A","property":"position","value":{"type":"numbers","value":[3,4]}}]"#
        .replace('\n', " ");
    let preview = composing(&first, &edits, "");

    let looking = session(&scratch, &[Permission::Edit], true)?;
    let found = code(&looking, "compose_scene", &preview);
    assert_eq!(found.as_deref(), Some("permission_denied"));
    let stranger = session(&scratch, &both, false)?;
    let found = code(&stranger, "compose_scene", &preview);
    assert_eq!(found.as_deref(), Some("untrusted_project"));

    // Looking writes nothing, and takes no permission to edit.
    let runner = session(&scratch, &[Permission::Execute], true)?;
    let seen = done(&runner, "compose_scene", &preview)?;
    assert_eq!(flag(&seen, "applied"), Some(false));
    assert!(!seen.get("sets").ok_or("no sets")?.list().is_empty());
    let proposal = said(&seen, "proposal")?.to_owned();
    assert_eq!(fs::read_to_string(&scene)?, MAIN);
    let asked = [r#","apply":true,"proposal":""#, &proposal, "\""].concat();
    let apply = composing(&first, &edits, &asked);
    let found = code(&runner, "compose_scene", &apply);
    assert_eq!(found.as_deref(), Some("permission_denied"));
    let unseen = composing(&first, &edits, r#","apply":true"#);
    let found = code(&editing, "compose_scene", &unseen);
    assert_eq!(found.as_deref(), Some("confirmation_required"));
    let other = composing(
        &first,
        &edits,
        r#","apply":true,"proposal":"0000000000000000""#,
    );
    let found = code(&editing, "compose_scene", &other);
    assert_eq!(found.as_deref(), Some("stale_revision"));
    assert_eq!(fs::read_to_string(&scene)?, MAIN);
    let found = code(&editing, "undo_scene", "{}");
    assert_eq!(found.as_deref(), Some("not_found"));

    let did = done(&editing, "compose_scene", &apply)?;
    assert_eq!(flag(&did, "applied"), Some(true));
    let composed = fs::read_to_string(&scene)?;
    assert!(composed.contains("name=\"B\""), "{composed}");
    assert!(composed.contains("position = Vector2(3, 4)"), "{composed}");
    let second = written(&did, "revision")?;
    assert_ne!(first, second);
    let found = code(&editing, "compose_scene", &apply);
    assert_eq!(found.as_deref(), Some("stale_revision"));

    let node = r#"{"scene":"res://main.tscn","node":"A"}"#;
    let held = done(&editing, "inspect_scene", node)?;
    let properties = held.get("properties").ok_or("no properties")?.list();
    let position = properties
        .iter()
        .find(|held| held.get("name").and_then(Json::text) == Some("position"));
    let position = position.ok_or("no position")?;
    assert_eq!(flag(position, "overridden"), Some(true));
    assert_eq!(said(position, "type")?, "numbers");

    // The history is that of the session, over every request of it.
    let later = editing.stopped_by(Arc::default());
    let back = done(&later, "undo_scene", "{}")?;
    assert_eq!(flag(&back, "applied"), Some(true));
    assert_eq!(fs::read_to_string(&scene)?, MAIN);
    let found = code(&runner, "undo_scene", "{}");
    assert_eq!(found.as_deref(), Some("permission_denied"));
    done(&editing, "undo_scene", r#"{"redo":true}"#)?;
    assert_eq!(fs::read_to_string(&scene)?, composed);
    // A project that is no longer trusted is not written back to either.
    let distrusted = editing.stopped_by(Arc::default()).with(Toolchain {
        trust: false,
        ..editing.toolchain().clone()
    });
    let found = code(&distrusted, "undo_scene", "{}");
    assert_eq!(found.as_deref(), Some("untrusted_project"));
    assert_eq!(fs::read_to_string(&scene)?, composed);

    // Taking a node away is confirmed, and a refused edit changes nothing.
    let remove = r#"[{"op":"remove_node","node":"B"}]"#;
    let seen = done(&editing, "compose_scene", &composing(&second, remove, ""))?;
    let asked = [
        r#","apply":true,"proposal":""#,
        said(&seen, "proposal")?,
        "\"",
    ]
    .concat();
    let found = code(
        &editing,
        "compose_scene",
        &composing(&second, remove, &asked),
    );
    assert_eq!(found.as_deref(), Some("confirmation_required"));
    let root = composing(&second, r#"[{"op":"remove_node","node":"."}]"#, "");
    let found = code(&editing, "compose_scene", &root);
    assert_eq!(found.as_deref(), Some("edit_refused"));
    let theirs = composing(&second, remove, "").replace("res://main", "res://addons/theirs");
    let found = code(&editing, "compose_scene", &theirs);
    assert_eq!(found.as_deref(), Some("protected_path"));
    assert_eq!(fs::read_to_string(&scene)?, composed);

    // A scene that changed since is not taken back over what it holds now.
    let changed = [
        &composed,
        "\n[node name=\"C\" type=\"Node\" parent=\".\"]\n",
    ]
    .concat();
    fs::write(&scene, &changed)?;
    let found = code(&editing, "undo_scene", "{}");
    assert_eq!(found.as_deref(), Some("stale_revision"));
    assert_eq!(fs::read_to_string(&scene)?, changed);
    Ok(())
}

/// Windows finds a file by any case; an exported game does not.
#[test]
fn a_file_is_named_only_in_the_case_the_disk_spells_it() -> Outcome {
    let scratch = project()?;
    let reading = open(&scratch, &[])?;
    let main = r#"{"scene":"res://main.tscn"}"#;
    let revision = written(&done(&reading, "inspect_scene", main)?, "revision")?;
    let other = r#"{"scene":"res://Main.tscn"}"#;
    let found = code(&reading, "inspect_scene", other);
    assert_eq!(found.as_deref(), Some("malformed_request"));
    let stranger = session(&scratch, &[Permission::Execute], false)?;
    for (given, why) in [
        ("res://Addons/theirs.tscn", "malformed_request"),
        ("res://addons/Theirs.tscn", "malformed_request"),
        // As spelled, it goes on to ask for what composing takes.
        ("res://addons/theirs.tscn", "untrusted_project"),
    ] {
        let edits = [
            r#"[{"op":"instance_scene","parent":".","name":"B","scene":""#,
            given,
            r#""}]"#,
        ]
        .concat();
        let found = code(
            &stranger,
            "compose_scene",
            &composing(&revision, &edits, ""),
        );
        assert_eq!(found.as_deref(), Some(why), "{given}");
    }
    Ok(())
}

/// A list of paths to nodes is given the places of the nodes, as one path is given one.
#[test]
fn the_nodes_of_a_list_of_paths_are_read_from_an_edit() -> Outcome {
    let held = r#"[{"op":"set_property","node":"A","property":"extra_bags","value":{"type":"nodes","value":["B","C/D"]}}]"#;
    let held = parse_json(held).ok_or("not json")?;
    let read = super::super::scene_edits::read(held.list().to_vec());
    let places = vec![String::from("B"), String::from("C/D")];
    let expected = SceneEdit::Set {
        node: "A".into(),
        property: "extra_bags".into(),
        value: PropertyValue::Nodes(places),
    };
    assert_eq!(read.map_err(|_| "refused")?, [expected]);
    Ok(())
}

#[test]
fn a_value_to_copy_is_named_by_both_nodes_and_the_property() -> Outcome {
    let held = r#"[{"op":"copy_property","from":"A","node":"B/C","property":"tile_map_data"}]"#;
    let held = parse_json(held).ok_or("not json")?;
    let read = super::super::scene_edits::read(held.list().to_vec());
    let expected = SceneEdit::CopyProperty {
        from: "A".into(),
        node: "B/C".into(),
        property: "tile_map_data".into(),
    };
    assert_eq!(read.map_err(|_| "refused")?, [expected]);
    Ok(())
}

#[test]
fn a_resource_to_make_unique_is_named_by_node_and_property() -> Outcome {
    let held = r#"[{"op":"make_unique","node":"A","property":"tile_set"}]"#;
    let held = parse_json(held).ok_or("not json")?;
    let read = super::super::scene_edits::read(held.list().to_vec());
    let expected = SceneEdit::MakeUnique {
        node: "A".into(),
        property: "tile_set".into(),
    };
    assert_eq!(read.map_err(|_| "refused")?, [expected]);
    Ok(())
}

#[test]
fn a_scene_takes_a_shader_of_its_own() -> Outcome {
    let scratch = project()?;
    let scene = game(&scratch).join("main.tscn");
    let text = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"ColorRect\"]\n";
    fs::write(&scene, text)?;
    let both = [Permission::Edit, Permission::Execute];
    let editing = session(&scratch, &both, true)?;
    let held = done(&editing, "inspect_scene", r#"{"scene":"res://main.tscn"}"#)?;
    let first = written(&held, "revision")?;
    let edits = r#"[{"op":"set_property","node":".","property":"material","value":{"type":"new","value":"ShaderMaterial"}},
        {"op":"set_property","node":".","property":"material:shader","value":{"type":"new","value":"Shader"}},
        {"op":"set_property","node":".","property":"material:shader:code","value":{"type":"text","value":"shader_type canvas_item;"}}]"#
        .replace('\n', " ");
    let seen = done(&editing, "compose_scene", &composing(&first, &edits, ""))?;
    let proposal = said(&seen, "proposal")?.to_owned();
    let asked = [r#","apply":true,"proposal":""#, &proposal, "\""].concat();
    done(
        &editing,
        "compose_scene",
        &composing(&first, &edits, &asked),
    )?;
    let composed = fs::read_to_string(&scene)?;
    assert!(composed.contains("shader_type canvas_item;"), "{composed}");
    Ok(())
}

#[test]
fn a_theme_of_the_scene_takes_an_item_it_does_not_hold() -> Outcome {
    let scratch = project()?;
    let scene = game(&scratch).join("main.tscn");
    let text = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Control\"]\n";
    fs::write(&scene, text)?;
    let both = [Permission::Edit, Permission::Execute];
    let editing = session(&scratch, &both, true)?;
    let held = done(&editing, "inspect_scene", r#"{"scene":"res://main.tscn"}"#)?;
    let first = written(&held, "revision")?;
    let edits = r#"[{"op":"set_property","node":".","property":"theme","value":{"type":"new","value":"Theme"}},
        {"op":"set_property","node":".","property":"theme:Button/font_sizes/font_size","value":{"type":"int","value":18}},
        {"op":"set_property","node":".","property":"theme:Button/colors/font_color","value":{"type":"numbers","value":[1,0,0,1]}}]"#
        .replace('\n', " ");
    let seen = done(&editing, "compose_scene", &composing(&first, &edits, ""))?;
    let proposal = said(&seen, "proposal")?.to_owned();
    let asked = [r#","apply":true,"proposal":""#, &proposal, "\""].concat();
    done(
        &editing,
        "compose_scene",
        &composing(&first, &edits, &asked),
    )?;
    let composed = fs::read_to_string(&scene)?;
    let wanted = [
        "Button/font_sizes/font_size = 18",
        "Button/colors/font_color = Color(1, 0, 0, 1)",
    ];
    for line in wanted {
        assert!(composed.contains(line), "{composed}");
    }
    Ok(())
}

/// A skeleton of a hundred bones has more properties than one answer holds.
#[test]
fn the_properties_of_a_node_are_read_in_pages() -> Outcome {
    let scratch = project()?;
    let mut rig = String::from("[gd_scene format=3]\n\n[node name=\"Rig\" type=\"Skeleton3D\"]\n");
    for bone in 0..100 {
        let bone = bone.to_string();
        rig.extend(["bones/", &bone, "/name = \"b", &bone, "\"\n"]);
    }
    fs::write(game(&scratch).join("rig.tscn"), rig)?;
    let reading = session(&scratch, &[Permission::Execute], true)?;
    let mut names = Vec::new();
    let mut offset = 0;
    let total = loop {
        // The first page is the one asked for without an offset.
        let from = [r#","properties_offset":"#, &offset.to_string()].concat();
        let from = if offset == 0 { "" } else { &from };
        let asked = [r#"{"scene":"res://rig.tscn","node":".""#, from, "}"].concat();
        let held = done(&reading, "inspect_scene", &asked)?;
        let page = held.get("properties").ok_or("no properties")?.list();
        assert!(!page.is_empty() && page.len() <= 500, "{}", page.len());
        let named = page.iter().filter_map(|held| held.get("name")?.text());
        names.extend(named.map(str::to_owned));
        let total = held.get("properties_total").and_then(Json::whole);
        let next = held.get("properties_next").ok_or("no next")?;
        match next.whole() {
            Some(next) => offset = next,
            None => break total.ok_or("no total")?,
        }
    };
    assert!(offset > 0 && total > 512, "{offset} {total}");
    assert_eq!(i64::try_from(names.len())?, total);
    for wanted in ["bones/0/name", "bones/99/scale"] {
        assert_eq!(names.iter().filter(|held| *held == wanted).count(), 1);
    }
    let alone = r#"{"scene":"res://rig.tscn","properties_offset":1}"#;
    let found = code(&reading, "inspect_scene", alone);
    assert_eq!(found.as_deref(), Some("malformed_request"));
    Ok(())
}
