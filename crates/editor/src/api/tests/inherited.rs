//! A scene that `create_scene` makes from another: what it writes, what it refuses, and
//! that what is changed in what it inherits is saved with it and read again.

use super::super::access::Permission;
use super::Outcome;
use super::scene::{code, composing, done, flag, game, open, project, said, session, written};
use builder::Json;
use std::fs;

const BASE: &str = "[gd_scene format=3 uid=\"uid://binherit1base\"]\n\n[node name=\"Base\" type=\"Node2D\"]\n\n[node name=\"A\" type=\"Node2D\" parent=\".\"]\n";
const HEIR: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://binherit1base\" path=\"res://base.tscn\" id=\"1\"]\n\n[node name=\"Heir\" instance=ExtResource(\"1\")]\n";
const ASKED: &str =
    r#"{"scene":"res://levels/heir.tscn","inherits":"res://base.tscn","name":"Heir"}"#;

#[test]
fn a_scene_is_made_from_another_and_from_nothing_that_is_not_one() -> Outcome {
    let scratch = project()?;
    let game = game(&scratch);
    fs::write(game.join("base.tscn"), BASE)?;
    fs::write(
        game.join("broken.tscn"),
        "[gd_scene format=3]\n\n[node name=\n",
    )?;
    let resource = "[gd_resource type=\"Theme\" format=3]\n\n[resource]\n";
    fs::write(game.join("theme.tscn"), resource)?;
    let heir = game.join("levels").join("heir.tscn");
    let editing = open(&scratch, &[Permission::Edit])?;

    for (from, why) in [
        (
            r#""class":"Node2D","inherits":"res://base.tscn","#,
            "malformed_request",
        ),
        ("", "malformed_request"),
        (r#""inherits":"res://none.tscn","#, "not_found"),
        (r#""inherits":"base.tscn","#, "outside_project"),
        (r#""inherits":"res://../base.tscn","#, "outside_project"),
        (r#""inherits":"res://Base.tscn","#, "malformed_request"),
        (r#""inherits":"res://project.godot","#, "malformed_request"),
        (r#""inherits":"res://broken.tscn","#, "malformed_request"),
        (r#""inherits":"res://theme.tscn","#, "malformed_request"),
    ] {
        let asked = [
            r#"{"scene":"res://levels/heir.tscn","#,
            from,
            r#""name":"Heir"}"#,
        ]
        .concat();
        let found = code(&editing, "create_scene", &asked);
        assert_eq!(found.as_deref(), Some(why), "{from}");
    }
    let dry = ASKED.replace('}', r#","dry_run":true}"#);
    let seen = done(&editing, "create_scene", &dry)?;
    assert_eq!(flag(&seen, "written"), Some(false));
    assert!(!heir.exists());

    let made = done(&editing, "create_scene", ASKED)?;
    assert_eq!(flag(&made, "written"), Some(true));
    assert_eq!(fs::read_to_string(&heir)?, HEIR);
    let held = done(
        &editing,
        "inspect_scene",
        r#"{"scene":"res://levels/heir.tscn"}"#,
    )?;
    let nodes = held.get("nodes").ok_or("no nodes")?.list();
    let paths: Vec<_> = nodes
        .iter()
        .filter_map(|node| node.get("path")?.text())
        .collect();
    // The nodes of the base are listed with the heir, marked with where they come from.
    assert_eq!(paths, [".", "A"]);
    let child = nodes.get(1).ok_or("no child")?;
    assert_eq!(said(child, "origin")?, "inherited");
    assert_eq!(said(child, "from")?, "res://base.tscn");
    assert_eq!(said(child, "class")?, "Node2D");
    let root = nodes.first().ok_or("no root")?;
    assert_eq!(said(root, "from")?, "res://base.tscn");
    assert_eq!(said(root, "class")?, "Node2D");
    Ok(())
}

#[test]
fn what_is_changed_in_an_inherited_node_is_saved_with_the_heir_and_read_again() -> Outcome {
    let scratch = project()?;
    let game = game(&scratch);
    fs::write(game.join("base.tscn"), BASE)?;
    let heir = game.join("levels").join("heir.tscn");
    let both = [Permission::Edit, Permission::Execute];
    let editing = session(&scratch, &both, true)?;
    let made = done(&editing, "create_scene", ASKED)?;
    let first = written(&made, "revision")?;
    let edits = r#"[{"op":"set_property","node":"A","property":"position","value":{"type":"numbers","value":[3,4]}}]"#;
    let on_heir = |rest: &str| {
        composing(&first, edits, rest).replace("res://main.tscn", "res://levels/heir.tscn")
    };
    let seen = done(&editing, "compose_scene", &on_heir(""))?;
    let asked = [
        r#","apply":true,"proposal":""#,
        said(&seen, "proposal")?,
        "\"",
    ]
    .concat();
    done(&editing, "compose_scene", &on_heir(&asked))?;

    let saved = fs::read_to_string(&heir)?;
    assert!(saved.contains("instance=ExtResource("), "{saved}");
    assert!(saved.contains("position = Vector2(3, 4)"), "{saved}");
    assert!(!saved.contains("name=\"A\" type="), "{saved}");
    assert_eq!(fs::read_to_string(game.join("base.tscn"))?, BASE);
    let node = r#"{"scene":"res://levels/heir.tscn","node":"A"}"#;
    let held = done(&editing, "inspect_scene", node)?;
    let properties = held.get("properties").ok_or("no properties")?.list();
    let position = properties
        .iter()
        .find(|held| held.get("name").and_then(Json::text) == Some("position"));
    let position = position.ok_or("no position")?;
    assert_eq!(flag(position, "overridden"), Some(true));

    // What is given back is the base's again, and leaves the heir's file.
    let second = written(&held, "revision")?;
    let edits = r#"[{"op":"reset_property","node":"A","property":"position"}]"#;
    let on_heir = |rest: &str| {
        composing(&second, edits, rest).replace("res://main.tscn", "res://levels/heir.tscn")
    };
    let seen = done(&editing, "compose_scene", &on_heir(""))?;
    let asked = [
        r#","apply":true,"proposal":""#,
        said(&seen, "proposal")?,
        "\"",
    ]
    .concat();
    done(&editing, "compose_scene", &on_heir(&asked))?;
    let saved = fs::read_to_string(&heir)?;
    assert!(!saved.contains("position ="), "{saved}");
    assert!(saved.contains("instance=ExtResource("), "{saved}");
    Ok(())
}
