//! A node plays on one of the buses the project declares: composing its scene keeps the bus it
//! had and gives it another.

use super::super::Game;
use super::set;
use crate::support::Outcome;
use builder::{PropertyValue, Refusal};
use std::fs;

const LAYOUT: &str = "[gd_resource type=\"AudioBusLayout\" format=3]\n\n[resource]\nbus/1/name = &\"SFX\"\nbus/1/send = &\"Master\"\nbus/2/name = &\"UI\"\nbus/2/send = &\"Master\"\n";
const SOUNDS: &str = "[gd_scene format=3]\n\n[node name=\"Sounds\" type=\"Node\"]\n\n[node name=\"Step\" type=\"AudioStreamPlayer\" parent=\".\"]\n\n[node name=\"Click\" type=\"AudioStreamPlayer\" parent=\".\"]\nbus = &\"UI\"\n";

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
