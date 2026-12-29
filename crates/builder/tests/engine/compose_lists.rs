//! A list of paths to nodes: given nodes of the scene by their places, and read back as such.

use super::{Game, held, set};
use crate::desk::Desk;
use crate::support::{Made, Outcome};
use crate::{launch, repository, store_of, turn};
use builder::{ComposeError, Profile, PropertyValue, Refusal, ValueKind, install};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::graph::{Builtin, DataType, Element, Literal};

const TOP: &str = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"Hero\" type=\"Stash\" parent=\".\"]\n\n[node name=\"Bag\" type=\"Node\" parent=\"Hero\"]\n\n[node name=\"Chest\" type=\"Node\" parent=\".\"]\n";

/// A class that keeps a list of paths to nodes.
fn stash() -> Made<Desk> {
    let mut desk = Desk::new(0x5c4)?;
    let stash = desk.class("Stash", "Node2D")?;
    let paths = DataType::List(Element::Builtin(Builtin::NodePath));
    desk.exported(stash, "bags", Literal::default_of(paths))?;
    Ok(desk)
}

#[test]
fn a_list_of_paths_is_given_nodes_of_the_scene() -> Outcome {
    let generated = stash()?.made()?;
    let project = repository().join("target/game-project-compose-lists");
    {
        let _turn = turn(Profile::Debug)?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    fs::write(project.join("top.tscn"), TOP)?;
    let game = Game {
        project,
        state: repository().join("target/game-project-compose-lists-state"),
        engine: launch::godot()?,
    };
    let scene = "res://top.tscn";
    let bags = |places: &[&str]| {
        let places = places.iter().map(|held| (*held).to_owned()).collect();
        set("Hero", "bags", PropertyValue::Nodes(places))
    };
    // Each is a place from the root; the node holds the way from itself.
    let text = game.publish(&game.compose(scene, &[bags(&["Hero/Bag", "Chest"])])?)?;
    let written = "bags = Array[NodePath]([NodePath(\"Bag\"), NodePath(\"../Chest\")])";
    assert!(text.contains(written), "{text}");
    let read = game.inspect(scene, &[], "Hero")?;
    let kind = read.properties.iter().find(|held| held.name == "bags");
    assert_eq!(
        kind.map(|held| &held.kind),
        Some(&ValueKind::Nodes(Vec::new()))
    );
    let shown = "Array[NodePath]([NodePath(\"Bag\"), NodePath(\"../Chest\")])";
    assert_eq!(held(&read, "bags")?, (shown, "Array[NodePath]([])", true));
    let text = game.publish(&game.compose(scene, &[bags(&[])])?)?;
    assert!(!text.contains("bags"), "{text}");
    let kept = fs::read(game.project.join("top.tscn"))?;
    let missing = Refusal::Missing {
        node: "Gone".into(),
    };
    let done = game.compose(scene, &[bags(&["Chest", "Gone"])]);
    assert!(
        matches!(&done, Err(ComposeError::Refused(why)) if *why == missing),
        "{done:?}"
    );
    assert_eq!(fs::read(game.project.join("top.tscn"))?, kept);
    Ok(())
}
