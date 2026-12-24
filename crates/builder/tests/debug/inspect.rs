//! What the inspector of ability systems reads of a running game, through the
//! table its library writes for the debugger.

use crate::fixture::{SAY, installed_of, launch_of, log};
use crate::support::{Made, Outcome};
use compiler::{Generated, Input, compile};
use debugger::{Inspecting, Inspection, Part, Session, Stop};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use visual::authoring::Authoring;

/// Two nodes with an ability system each, and nothing that acts.
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Run\" type=\"Node\"]\n\n\
    [node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
    [node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
    attribute_sets = Array[String]([\"combatant\"])\n\n\
    [node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n\
    [node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\n\
    attribute_sets = Array[String]([\"combatant\"])\n";

fn sample() -> Made<Generated> {
    let text = include_str!("../../../../examples/action_sample/smith.fwdoc");
    let data = visual::document::decode(text).map_err(|_| "the sample does not decode")?;
    let authoring = Authoring::restore(&data).map_err(|_| "the sample does not restore")?;
    Ok(compile(&Input::capture(&authoring, |_| None)?)?)
}

#[test]
fn what_the_ability_systems_of_a_running_game_hold_is_read_from_it() -> Outcome {
    let held = installed_of(sample()?, "abilities", SAY)?;
    // Capped, so that the game lasts long enough to be looked at.
    fs::write(
        held.project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://run.tscn\"\nrun/max_fps=60\n",
    )?;
    fs::write(held.project.join("run.tscn"), SCENE)?;
    let mut launch = launch_of(&held, None)?;
    launch
        .arguments
        .extend(["--quit-after".into(), "240".into()]);
    let mut debug = Session::launch(&launch)?;
    let asked = Arc::new(Inspecting::default());
    asked.ask(true, 0);
    let readings = Arc::new(Mutex::new(Vec::<Inspection>::new()));
    let (into, choose) = (Arc::clone(&readings), Arc::clone(&asked));
    debug.follow_inspection(
        compiler::INSPECTED_SYMBOL,
        asked,
        Box::new(move |found| {
            // Once the first is read, the other system is chosen.
            let other = found.systems.iter().find(|system| system.name == "Foe");
            if let Some(other) = other {
                choose.ask(true, other.node);
            }
            if let Ok(mut into) = into.lock() {
                into.push(found);
            }
        }),
    );

    let end = debug.run(Duration::from_secs(90))?;
    assert_eq!(end, Stop::Exited(0), "{end:?}");
    let readings = readings.lock().map_err(|_| "the sink failed")?;
    let said = log(&held.project)?;
    let first = readings.first().ok_or(said.clone())?;
    let last = readings.last().ok_or("nothing was read")?;
    let mut names: Vec<&str> = first.systems.iter().map(|held| &*held.name).collect();
    names.sort_unstable();
    assert_eq!(names, ["Foe", "Hero"], "{said}");
    let foe = last.systems.iter().find(|held| held.name == "Foe");
    assert_eq!(Some(last.shown), foe.map(|held| held.node), "{readings:?}");
    let attributes = last.listing(Part::Attributes).ok_or("no attributes")?;
    let held: Vec<String> = attributes.rows.iter().map(|row| row.join("|")).collect();
    assert!(
        held.iter().any(|row| row == "Health|100|100")
            && held.iter().any(|row| row == "Mana|50|50"),
        "{held:?}"
    );
    assert_eq!(attributes.left_out, 0);
    Ok(())
}
