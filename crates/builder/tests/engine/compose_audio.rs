//! A node plays on one of the buses the project declares: composing its scene keeps the bus it
//! had and gives it another.

use super::super::Game;
use super::set;
use crate::support::Outcome;
use builder::{PropertyValue, Refusal, SceneEdit};
use std::fs;

const LAYOUT: &str = "[gd_resource type=\"AudioBusLayout\" format=3]\n\n[resource]\nbus/1/name = &\"SFX\"\nbus/1/send = &\"Master\"\nbus/2/name = &\"UI\"\nbus/2/send = &\"Master\"\n";
const SOUNDS: &str = "[gd_scene format=3]\n\n[node name=\"Sounds\" type=\"Node\"]\n\n[node name=\"Step\" type=\"AudioStreamPlayer\" parent=\".\"]\n\n[node name=\"Click\" type=\"AudioStreamPlayer\" parent=\".\"]\nbus = &\"UI\"\n";

/// A scene that names a bus the game adds when it runs, which no layout declares.
const PREFAB: &str = "[gd_scene format=3 uid=\"uid://bcompose1horn\"]\n\n[node name=\"Horn\" type=\"AudioStreamPlayer\"]\nbus = &\"Music\"\n";

#[test]
fn a_bus_the_game_adds_is_named_by_the_edit_and_kept() -> Outcome {
    let game = Game::new("compose-bus-added")?;
    fs::write(game.project.join("default_bus_layout.tres"), LAYOUT)?;
    fs::write(game.project.join("sounds.tscn"), SOUNDS)?;
    fs::write(game.project.join("horn.tscn"), PREFAB)?;
    let scene = "res://sounds.tscn";
    // What a scene already says stays said when something else of it changes.
    let quieter = [set(".", "volume_db", PropertyValue::Float(-3.0))];
    let text = game.publish(&game.compose("res://horn.tscn", &quieter)?)?;
    assert!(text.contains("bus = &\"Music\""), "{text}");
    // So does what a scene it takes apart says.
    let taken = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Horn".into(),
            scene: "res://horn.tscn".into(),
        },
        SceneEdit::MakeLocal {
            node: "Horn".into(),
        },
    ];
    let text = game.publish(&game.compose(scene, &taken)?)?;
    assert!(text.contains("bus = &\"Music\""), "{text}");
    // A bus no scene says yet is stated as one the game adds: a text stays held to the layout,
    // so that a name written wrong is not taken.
    let refused = |node: &str, property: &str| Refusal::BadValue {
        node: node.into(),
        property: property.into(),
    };
    let text = set("Step", "bus", PropertyValue::Text("Voices".into()));
    let answer = game.compose(scene, &[text]);
    assert_eq!(answer.err(), Some(refused("Step", "bus").into()));
    let added = set("Step", "bus", PropertyValue::Bus("Voices".into()));
    let text = game.publish(&game.compose(scene, &[added])?)?;
    assert!(text.contains("bus = &\"Voices\""), "{text}");
    assert!(text.contains("bus = &\"Music\""), "{text}");
    // Only a property that names a bus takes one, of the properties that hold a name.
    let player = SceneEdit::Add {
        parent: ".".into(),
        name: "Anim".into(),
        class: "AnimationPlayer".into(),
    };
    let other = set("Anim", "autoplay", PropertyValue::Bus("Voices".into()));
    let answer = game.compose(scene, &[player, other]);
    assert_eq!(answer.err(), Some(refused("Anim", "autoplay").into()));
    let empty = set("Step", "bus", PropertyValue::Bus(String::new()));
    let answer = game.compose(scene, &[empty]);
    assert_eq!(answer.err(), Some(refused("Step", "bus").into()));
    Ok(())
}

#[test]
fn a_node_is_given_a_bus_of_the_project_and_keeps_the_one_it_had() -> Outcome {
    let scene = "res://sounds.tscn";
    let settings =
        "config_version=5\n\n[audio]\n\nbuses/default_bus_layout=\"res://sound/buses.tres\"\n";
    // Where the engine looks unasked, and where a setting names it.
    for (name, layout, settings) in [
        ("compose-bus", "default_bus_layout.tres", None),
        ("compose-bus-named", "sound/buses.tres", Some(settings)),
    ] {
        let game = Game::new(name)?;
        fs::create_dir_all(game.project.join("sound"))?;
        fs::write(game.project.join(layout), LAYOUT)?;
        if let Some(settings) = settings {
            fs::write(game.project.join("project.godot"), settings)?;
        }
        fs::write(game.project.join("sounds.tscn"), SOUNDS)?;
        let bus = |held: &str| set("Step", "bus", PropertyValue::Text(held.into()));
        let text = game.publish(&game.compose(scene, &[bus("SFX")])?)?;
        assert!(text.contains("bus = &\"SFX\""), "{text}");
        assert!(text.contains("bus = &\"UI\""), "{text}");
        // A bus the project does not declare is still refused.
        let refused = Refusal::BadValue {
            node: "Step".into(),
            property: "bus".into(),
        };
        let answer = game.compose(scene, &[bus("Nowhere")]);
        assert_eq!(answer.err(), Some(refused.into()));
    }
    Ok(())
}
