//! Properties of a composed scene: typed values and references, what an instance inherits, and
//! taking an override back. The engine writes a copy; a refusal leaves every file as it was.

#[path = "compose_audio.rs"]
mod audio;
#[path = "compose_bake.rs"]
mod bake;
#[path = "compose_class.rs"]
mod class;
#[path = "compose_copy.rs"]
mod copy;
#[path = "compose_held.rs"]
mod dynamic;
#[path = "import_options.rs"]
mod importing;
#[path = "compose_keys_kept.rs"]
mod kept;
#[path = "compose_keys.rs"]
mod keyed;
#[path = "compose_lists.rs"]
mod lists;
#[path = "compose_local.rs"]
mod local;
#[path = "compose_own.rs"]
mod own;
#[path = "compose_rename.rs"]
mod renaming;
#[path = "compose_unique.rs"]
mod unique;

use super::Game;
use crate::desk::Desk;
use crate::support::{Made, Outcome};
use crate::{launch, repository, store_of, turn};
use builder::{
    ComposeError, Composition, Inspection, Profile, PropertyValue, Refusal, SceneEdit, ValueKind,
    inspect, install,
};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::graph::{DataType, Element, Literal};

const CARD: &str = "[gd_scene format=3 uid=\"uid://bcompose2card\"]\n\n[node name=\"Card\" type=\"Sprite2D\"]\nposition = Vector2(10, 20)\n\n[node name=\"Mark\" type=\"Node2D\" parent=\".\"]\n";
const DESK: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://bcompose2card\" path=\"res://card.tscn\" id=\"1\"]\n\n[node name=\"Desk\" type=\"Node2D\"]\n\n[node name=\"Aimed\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"Follow\" type=\"RemoteTransform2D\" parent=\".\"]\n\n[node name=\"Card\" parent=\".\" instance=ExtResource(\"1\")]\nposition = Vector2(50, 60)\n";
const TALL: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://bcompose2card\" path=\"res://card.tscn\" id=\"1\"]\n\n[node name=\"Tall\" instance=ExtResource(\"1\")]\nposition = Vector2(7, 7)\n";
const SHADE: &str = "[gd_resource type=\"GradientTexture1D\" format=3]\n\n[resource]\nwidth = 32\n";

fn set(node: &str, property: &str, value: PropertyValue) -> SceneEdit {
    SceneEdit::Set {
        node: node.into(),
        property: property.into(),
        value,
    }
}

fn reset(node: &str, property: &str) -> SceneEdit {
    SceneEdit::Reset {
        node: node.into(),
        property: property.into(),
    }
}

impl Game {
    fn inspect(&self, scene: &str, edits: &[SceneEdit], node: &str) -> Made<Inspection> {
        let request = Composition {
            root: &self.state,
            engine: Some(&self.engine),
            project: &self.project,
            scene,
            edits,
        };
        Ok(inspect(&request, node, &AtomicBool::new(false))?)
    }
}

/// What the value, the inherited value and the mark of a property say.
fn held<'a>(read: &'a Inspection, name: &str) -> Made<(&'a str, &'a str, bool)> {
    let found = read.properties.iter().find(|held| held.name == name);
    let found = found.ok_or_else(|| ["no property ", name].concat())?;
    Ok((&found.value, &found.inherited, found.overridden))
}

fn prepared(name: &str) -> Made<Game> {
    let game = Game::new(name)?;
    for (file, text) in [
        ("card.tscn", CARD),
        ("desk.tscn", DESK),
        ("tall.tscn", TALL),
        ("shade.tres", SHADE),
    ] {
        fs::write(game.project.join(file), text)?;
    }
    Ok(game)
}

#[test]
fn an_instance_shows_what_it_inherits_and_an_override_is_reset_to_it() -> Outcome {
    let game = prepared("compose-inherited")?;
    let desk = "res://desk.tscn";
    let read = game.inspect(desk, &[], "Card")?;
    assert_eq!(read.from.as_deref(), Some("res://card.tscn"));
    assert_eq!(
        held(&read, "position")?,
        ("Vector2(50, 60)", "Vector2(10, 20)", true)
    );
    assert_eq!(held(&read, "visible")?, ("true", "true", false));
    let kind = |name: &str| {
        let found = read.properties.iter().find(|held| held.name == name);
        found.map(|held| held.kind.clone())
    };
    assert_eq!(kind("position"), Some(ValueKind::Numbers(2)));
    assert_eq!(kind("z_index"), Some(ValueKind::Int));
    let Some(ValueKind::Resource(taken)) = kind("texture") else {
        return Err("a texture is no resource".into());
    };
    // Every class of picture the engine has, and nothing else.
    let takes = |class: &str| taken.iter().any(|held| held == class);
    assert!(
        takes("Texture2D") && takes("CompressedTexture2D"),
        "{taken:?}"
    );
    assert!(takes("GradientTexture1D"), "{taken:?}");
    assert!(!takes("AudioStreamOggVorbis"), "{taken:?}");
    // Looking writes nothing.
    assert_eq!(fs::read(game.project.join("desk.tscn"))?, DESK.as_bytes());

    let proposal = game.compose(desk, &[reset("Card", "position")])?;
    let row = proposal.sets.first().ok_or("no row")?;
    assert_eq!(
        (row.node.as_str(), row.property.as_str()),
        ("Card", "position")
    );
    assert_eq!(
        (row.before.as_str(), row.after.as_str()),
        ("Vector2(50, 60)", "Vector2(10, 20)")
    );
    let text = game.publish(&proposal)?;
    assert!(!text.contains("position"), "{text}");
    assert!(text.contains("instance=ExtResource("), "{text}");
    // Undo writes the other side of the proposal, and the override is there again.
    let file = proposal.files.first().ok_or("no file")?;
    assert_eq!(file.before, DESK.as_bytes());

    // The root of an heir resets to the scene it inherits.
    let tall = "res://tall.tscn";
    let read = game.inspect(tall, &[], ".")?;
    assert_eq!(
        held(&read, "position")?,
        ("Vector2(7, 7)", "Vector2(10, 20)", true)
    );
    let text = game.publish(&game.compose(tall, &[reset(".", "position")])?)?;
    assert!(!text.contains("position"), "{text}");
    assert!(text.contains("instance=ExtResource("), "{text}");
    Ok(())
}

#[test]
fn typed_values_and_references_are_set_and_then_held_to() -> Outcome {
    let game = prepared("compose-values")?;
    let desk = "res://desk.tscn";
    let edits = [
        set("Card", "visible", PropertyValue::Bool(false)),
        set("Card", "z_index", PropertyValue::Int(3)),
        set("Card", "skew", PropertyValue::Float(0.1)),
        set(
            "Card",
            "modulate",
            PropertyValue::Numbers(vec![1.0, 0.0, 0.0, 1.0]),
        ),
        set(
            "Card",
            "texture",
            PropertyValue::Resource("res://shade.tres".into()),
        ),
        set("Follow", "remote_path", PropertyValue::Node("Aimed".into())),
        set(
            "Aimed",
            "editor_description",
            PropertyValue::Text("Here".into()),
        ),
    ];
    let proposal = game.compose(desk, &edits)?;
    assert_eq!(fs::read(game.project.join("desk.tscn"))?, DESK.as_bytes());
    assert_eq!(proposal.sets.len(), edits.len());
    // A resource that changes after the preview makes it stale.
    fs::write(game.project.join("shade.tres"), SHADE.replace("32", "64"))?;
    assert!(proposal.unchanged(&game.project).is_err());
    fs::write(game.project.join("shade.tres"), SHADE)?;
    let text = game.publish(&proposal)?;
    for expected in [
        "visible = false",
        "z_index = 3",
        "skew = 0.1",
        "modulate = Color(1, 0, 0, 1)",
        "path=\"res://shade.tres\"",
        "texture = ExtResource(",
        "remote_path = NodePath(\"../Aimed\")",
        "editor_description = \"Here\"",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    // The reference is held to from now on.
    let renamed = game.compose(
        desk,
        &[SceneEdit::Rename {
            node: "Aimed".into(),
            name: "Else".into(),
        }],
    );
    assert!(
        matches!(
            &renamed,
            Err(ComposeError::Refused(Refusal::Referenced { by, .. })) if by == "Follow"
        ),
        "{renamed:?}"
    );
    let back = [
        set("Card", "texture", PropertyValue::Nothing),
        reset("Card", "visible"),
        set("Follow", "remote_path", PropertyValue::Nothing),
    ];
    let text = game.publish(&game.compose(desk, &back)?)?;
    for gone in ["shade.tres", "visible", "remote_path"] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    // Setting what is inherited writes nothing.
    let same = set("Card", "visible", PropertyValue::Bool(true));
    assert!(game.compose(desk, &[same])?.files.is_empty());
    Ok(())
}

#[test]
fn a_value_that_cannot_be_given_is_refused_and_changes_nothing() -> Outcome {
    let game = prepared("compose-values-refused")?;
    let desk = "res://desk.tscn";
    let property = |name: &str| (String::from("Card"), String::from(name));
    let bad = |name: &str| {
        let (node, property) = property(name);
        Refusal::BadValue { node, property }
    };
    let none = |name: &str| {
        let (node, property) = property(name);
        Refusal::NoProperty { node, property }
    };
    let text = |held: &str| PropertyValue::Text(held.into());
    for (edit, expected) in [
        (
            set("Card", "nothing_of_it", text("a")),
            none("nothing_of_it"),
        ),
        (
            set("Card", "script", PropertyValue::Nothing),
            none("script"),
        ),
        (reset("Card", "nothing_of_it"), none("nothing_of_it")),
        (set("Card", "visible", text("no")), bad("visible")),
        (
            set("Card", "position", PropertyValue::Numbers(vec![1.0])),
            bad("position"),
        ),
        (
            set(
                "Card",
                "texture",
                PropertyValue::Resource("res://card.tscn".into()),
            ),
            bad("texture"),
        ),
        (
            set(
                "Card",
                "texture",
                PropertyValue::Resource("res://gone.tres".into()),
            ),
            Refusal::NotAResource {
                path: "res://gone.tres".into(),
            },
        ),
        (
            set("Card", "rotation", PropertyValue::Float(f64::NAN)),
            Refusal::NotFinite {
                node: "Card".into(),
            },
        ),
        (
            set("Card/Mark", "visible", PropertyValue::Bool(false)),
            Refusal::Instanced {
                node: "Card/Mark".into(),
            },
        ),
        (
            set("Follow", "remote_path", PropertyValue::Node("Gone".into())),
            Refusal::Missing {
                node: "Gone".into(),
            },
        ),
    ] {
        game.refused(desk, edit, &expected)?;
    }
    assert_eq!(fs::read(game.project.join("desk.tscn"))?, DESK.as_bytes());
    Ok(())
}

/// A class that keeps a node, a resource of the game and a list of texts.
fn hero() -> Made<Desk> {
    let mut desk = Desk::new(0x5c3)?;
    let node = desk.taken("Node2D")?;
    let perk = desk.class("Perk", "Resource")?;
    desk.exported(perk, "power", Literal::Integer(3))?;
    let hero = desk.class("Hero", "Node2D")?;
    desk.exported(hero, "target", Literal::Null(node))?;
    desk.exported(hero, "gift", Literal::Null(perk))?;
    let none = Literal::default_of(DataType::List(Element::Text));
    desk.exported(hero, "sets", none)?;
    Ok(desk)
}

#[test]
fn a_node_and_a_resource_of_the_game_are_given_to_a_member() -> Outcome {
    let generated = hero()?.made()?;
    let project = repository().join("target/game-project-compose-members");
    {
        let _turn = turn(Profile::Debug)?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    let top = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"Hero\" type=\"Hero\" parent=\".\"]\n\n[node name=\"Aim\" type=\"Node2D\" parent=\".\"]\n";
    fs::write(project.join("top.tscn"), top)?;
    let perk = "[gd_resource type=\"Perk\" format=3]\n\n[resource]\npower = 5\n";
    fs::write(project.join("perk.tres"), perk)?;
    fs::write(project.join("shade.tres"), SHADE)?;
    let game = Game {
        project,
        state: repository().join("target/game-project-compose-members-state"),
        engine: launch::godot()?,
    };
    let scene = "res://top.tscn";
    let target = set("Hero", "target", PropertyValue::Node("Aim".into()));
    let gift = |path: &str| set("Hero", "gift", PropertyValue::Resource(path.into()));
    let sets = PropertyValue::Texts(vec!["vital".into(), "say \"so\"".into()]);
    let sets = set("Hero", "sets", sets);
    let edits = [target, gift("res://perk.tres"), sets];
    let text = game.publish(&game.compose(scene, &edits)?)?;
    for expected in [
        "sets = Array[String]([\"vital\", \"say \\\"so\\\"\"])",
        "node_paths=PackedStringArray(\"target\")",
        "target = NodePath(\"../Aim\")",
        "path=\"res://perk.tres\"",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    // A scene that holds a node in a member is composed again, and shows it by its place.
    let read = game.inspect(scene, &[], "Hero")?;
    assert_eq!(held(&read, "target")?, ("node Aim", "null", true));
    assert_eq!(held(&read, "gift")?, ("res://perk.tres", "null", true));
    let sets = read.properties.iter().find(|held| held.name == "sets");
    assert_eq!(sets.map(|held| &held.kind), Some(&ValueKind::Texts));
    let written = fs::read(game.project.join("top.tscn"))?;
    for (edit, expected) in [
        (
            SceneEdit::Remove { node: "Aim".into() },
            Refusal::Referenced {
                by: "Hero".into(),
                property: "target".into(),
                path: String::new(),
            },
        ),
        (
            gift("res://shade.tres"),
            Refusal::BadValue {
                node: "Hero".into(),
                property: "gift".into(),
            },
        ),
        (
            set("Hero", "sets", PropertyValue::Text("vital".into())),
            Refusal::BadValue {
                node: "Hero".into(),
                property: "sets".into(),
            },
        ),
    ] {
        let done = game.compose(scene, &[edit]);
        assert!(
            matches!(&done, Err(ComposeError::Refused(why)) if *why == expected),
            "{done:?}"
        );
    }
    assert_eq!(fs::read(game.project.join("top.tscn"))?, written);
    let renamed = SceneEdit::Rename {
        node: "Aim".into(),
        name: "Mark".into(),
    };
    let text = game.publish(&game.compose(scene, &[renamed])?)?;
    assert!(text.contains("target = NodePath(\"../Mark\")"), "{text}");
    let text = game.publish(&game.compose(scene, &[reset("Hero", "target")])?)?;
    assert!(!text.contains("target"), "{text}");
    Ok(())
}

#[test]
fn a_mixer_takes_a_library_it_does_not_hold_yet() -> Outcome {
    let game = prepared("compose-library")?;
    let stage = "res://stage.tscn";
    let scene = "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node2D\"]\n\n[node name=\"Player\" type=\"AnimationPlayer\" parent=\".\"]\n";
    fs::write(game.project.join("stage.tscn"), scene)?;
    let library = "[gd_resource type=\"AnimationLibrary\" format=3]\n\n[resource]\n";
    fs::write(game.project.join("moves.tres"), library)?;
    let moves = PropertyValue::Resource("res://moves.tres".into());
    let edits = [set("Player", "libraries/", moves)];
    let text = game.publish(&game.compose(stage, &edits)?)?;
    assert!(text.contains("path=\"res://moves.tres\""), "{text}");
    assert!(text.contains("ExtResource("), "{text}");
    // Once held, it is a property the mixer lists like any other.
    let read = game.inspect(stage, &[], "Player")?;
    let (value, ..) = held(&read, "libraries/")?;
    assert!(value.contains("moves.tres"), "{value}");
    // And it gives it back.
    let reset = [SceneEdit::Reset {
        node: "Player".into(),
        property: "libraries/".into(),
    }];
    let text = game.publish(&game.compose(stage, &reset)?)?;
    assert!(!text.contains("moves.tres"), "{text}");
    // Only a mixer has libraries.
    let elsewhere = set(".", "libraries/", PropertyValue::Nothing);
    let refused = Refusal::NoProperty {
        node: ".".into(),
        property: "libraries/".into(),
    };
    game.refused(stage, elsewhere, &refused)
}

#[test]
fn cells_of_a_tile_map_layer_are_painted_and_erased() -> Outcome {
    let game = prepared("compose-cells")?;
    let stage = "res://stage.tscn";
    let tiles = "[gd_resource type=\"TileSet\" format=3]\n\n[sub_resource type=\"PlaceholderTexture2D\" id=\"picture\"]\nsize = Vector2(32, 16)\n\n[sub_resource type=\"TileSetAtlasSource\" id=\"atlas\"]\ntexture = SubResource(\"picture\")\n0:0/0 = 0\n1:0/0 = 0\n\n[resource]\nsources/0 = SubResource(\"atlas\")\n";
    fs::write(game.project.join("tiles.tres"), tiles)?;
    let scene = "[gd_scene format=3]\n\n[ext_resource type=\"TileSet\" path=\"res://tiles.tres\" id=\"1\"]\n\n[node name=\"Stage\" type=\"Node2D\"]\n\n[node name=\"Ground\" type=\"TileMapLayer\" parent=\".\"]\ntile_set = ExtResource(\"1\")\n";
    fs::write(game.project.join("stage.tscn"), scene)?;
    let paint = |cells: &[[i32; 6]]| SceneEdit::Cells {
        node: "Ground".into(),
        cells: cells.to_vec(),
    };
    let edits = [paint(&[[0, 0, 0, 0, 0, 0], [1, 0, 0, 1, 0, 0]])];
    let text = game.publish(&game.compose(stage, &edits)?)?;
    assert!(text.contains("tile_map_data = PackedByteArray("), "{text}");
    // Erasing every cell leaves the layer with none.
    let edits = [paint(&[[0, 0, -1, 0, 0, 0], [1, 0, -1, 0, 0, 0]])];
    let text = game.publish(&game.compose(stage, &edits)?)?;
    assert!(!text.contains("255, 255"), "{text}");
    let refused = Refusal::NoTile {
        node: "Ground".into(),
        cell: "(3, 0)".into(),
    };
    game.refused(stage, paint(&[[3, 0, 0, 1, 1, 0]]), &refused)?;
    let elsewhere = SceneEdit::Cells {
        node: ".".into(),
        cells: vec![[0, 0, 0, 0, 0, 0]],
    };
    let refused = Refusal::NotTiles { node: ".".into() };
    game.refused(stage, elsewhere, &refused)
}
