//! A list of paths to nodes: given nodes of the scene by their places, and read back as such.

use super::unique::unique;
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

const TITLE: &str = "[gd_scene format=3]\n\n[node name=\"Title\" type=\"Label\"]\n";
/// A scene that holds a resource of its own, in one node of three.
const HOLDING: &str = "[gd_scene format=3]\n\n[sub_resource type=\"SystemFont\" id=\"held\"]\n\n[node name=\"Top\" type=\"Label\"]\n\n[node name=\"Source\" type=\"Label\" parent=\".\"]\ntheme_override_fonts/font = SubResource(\"held\")\n\n[node name=\"Third\" type=\"Label\" parent=\".\"]\n";
const FONT: &str = "[gd_resource type=\"SystemFont\" format=3]\n\n[resource]\n";
const SHADES: &str = "[gd_resource type=\"Gradient\" format=3]\n\n[resource]\n";

/// The fallbacks of a font kept in the scene: a list of resources inside a resource, as the
/// sounds of what a cue plays. Nothing is imported and no game library is needed.
#[test]
fn a_list_of_resources_is_given_files_and_keeps_them_inside() -> Outcome {
    let game = Game::new("compose-resource-list")?;
    for (file, held) in [
        ("title.tscn", TITLE),
        ("serif.tres", FONT),
        ("mono.tres", FONT),
        ("shades.tres", SHADES),
    ] {
        fs::write(game.project.join(file), held)?;
    }
    let scene = "res://title.tscn";
    let font = "theme_override_fonts/font";
    let fallbacks = "theme_override_fonts/font:fallbacks";
    let list = |files: &[&str]| {
        let files = files.iter().map(|held| (*held).to_owned()).collect();
        set(".", fallbacks, PropertyValue::Resources(files))
    };
    let edits = [
        set(".", font, PropertyValue::New("FontVariation".into())),
        list(&["res://serif.tres", "res://mono.tres"]),
    ];
    let text = game.publish(&game.compose(scene, &edits)?)?;
    for kept in [
        "fallbacks = Array[Font]([ExtResource(",
        "path=\"res://serif.tres\"",
        "path=\"res://mono.tres\"",
    ] {
        assert!(text.contains(kept), "{kept}\n{text}");
    }
    // What is not of the class the list is of is not taken, and neither is a missing file.
    let kept = fs::read(game.project.join("title.tscn"))?;
    let refused = Refusal::BadValue {
        node: ".".into(),
        property: fallbacks.into(),
    };
    let wrong = list(&["res://serif.tres", "res://shades.tres"]);
    assert_eq!(game.compose(scene, &[wrong]).err(), Some(refused.into()));
    let refused = Refusal::NotAResource {
        path: "res://gone.tres".into(),
    };
    let gone = list(&["res://serif.tres", "res://gone.tres"]);
    assert_eq!(game.compose(scene, &[gone]).err(), Some(refused.into()));
    assert_eq!(fs::read(game.project.join("title.tscn"))?, kept);
    // Make Unique of a list keeps a copy of each item in the scene.
    let text = game.publish(&game.compose(scene, &[unique(".", fallbacks)])?)?;
    assert!(
        text.contains("fallbacks = Array[Font]([SubResource("),
        "{text}"
    );
    assert!(!text.contains("ext_resource"), "{text}");
    let read = game.inspect(scene, &[], ".")?;
    let found = read.properties.iter().find(|held| held.name == fallbacks);
    assert!(
        matches!(found.map(|held| &held.kind), Some(ValueKind::Resources(classes)) if classes.iter().any(|class| class == "SystemFont")),
        "{found:?}"
    );
    let text = game.publish(&game.compose(scene, &[list(&[])])?)?;
    assert!(!text.contains("fallbacks"), "{text}");
    Ok(())
}

/// What the scene holds itself has no file: it is named by the node and the property that
/// hold it, and by its position when that property holds a list, as the Inspector copies a
/// resource from one property to another.
#[test]
fn a_resource_the_scene_holds_is_named_by_its_place() -> Outcome {
    let game = Game::new("compose-resource-held")?;
    fs::write(game.project.join("title.tscn"), HOLDING)?;
    fs::write(game.project.join("serif.tres"), FONT)?;
    let scene = "res://title.tscn";
    let font = "theme_override_fonts/font";
    let fallbacks = "theme_override_fonts/font:fallbacks";
    let held = "Source:theme_override_fonts/font";
    let listed = |items: &[&str]| {
        let items = items.iter().map(|held| (*held).to_owned()).collect();
        set(".", fallbacks, PropertyValue::Resources(items))
    };
    let edits = [
        set(".", font, PropertyValue::New("FontVariation".into())),
        listed(&["res://serif.tres", held]),
    ];
    let text = game.publish(&game.compose(scene, &edits)?)?;
    // One resource, written once and held by both.
    assert_eq!(text.matches("type=\"SystemFont\" id=").count(), 1, "{text}");
    assert_eq!(text.matches("SubResource(\"held\")").count(), 2, "{text}");
    let second = [".:", fallbacks, ":1"].concat();
    let edits = [set("Third", font, PropertyValue::Resource(second))];
    let text = game.publish(&game.compose(scene, &edits)?)?;
    assert_eq!(text.matches("SubResource(\"held\")").count(), 3, "{text}");
    let kept = fs::read(game.project.join("title.tscn"))?;
    let not_held = |node: &str, property: &str| Refusal::NotOwn {
        node: node.into(),
        property: property.into(),
    };
    let past = [fallbacks, ":2"].concat();
    let file = [fallbacks, ":0"].concat();
    let gone = Refusal::Missing {
        node: "Gone".into(),
    };
    let unknown = Refusal::NoProperty {
        node: "Source".into(),
        property: "nothing_such".into(),
    };
    let plain = Refusal::NotAResource {
        path: "serif.tres".into(),
    };
    // Past the end, a file that is to be named as one, what is no resource, and no list.
    for (item, refused) in [
        ([".:", &past].concat(), not_held(".", &past)),
        ([".:", &file].concat(), not_held(".", &file)),
        ("Source:text".into(), not_held("Source", "text")),
        (".:text:0".into(), not_held(".", "text:0")),
        ("Gone:text".into(), gone),
        ("Source:nothing_such".into(), unknown),
        ("serif.tres".into(), plain),
    ] {
        let done = game.compose(scene, &[listed(&[&item])]);
        assert_eq!(done.err(), Some(refused.into()), "{item}");
    }
    assert_eq!(fs::read(game.project.join("title.tscn"))?, kept);
    Ok(())
}
