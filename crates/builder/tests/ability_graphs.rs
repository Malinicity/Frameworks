//! An ability written as a graph, built into a game and run in the engine: it
//! pays, waits, is saved and restored while it waits, answers a gameplay event,
//! cools down and is cancelled. A second graph says a line for each thing it
//! finds as expected, so the first thing that is not stops it.

#[path = "ability_graphs/driver.rs"]
mod driver;
#[path = "engine/launch.rs"]
mod launch;
#[path = "engine/lint.rs"]
mod lint;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/abilities/slash.rs"]
mod slash;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use builder::{Profile, Store, install};
use compiler::{Generated, Input, compile};
use driver::SAID;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};

const NAME: &str = "ability-graphs";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"ability_graphs\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[sub_resource type=\"AudioStreamWAV\" id=\"wav\"]\n\n\
[sub_resource type=\"CueEffectSet\" id=\"burst\"]\n\
sounds = Array[AudioStream]([SubResource(\"wav\")])\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n\
row_name = \"Brute\"\n\n\
[node name=\"Spare\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Spare\"]\n\n\
[node name=\"Cue\" type=\"CueNotify\" parent=\".\"]\n\
auto_destroy = false\n\
burst = SubResource(\"burst\")\n";

fn generated() -> Made<Generated> {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    // A scene may hold a node of the runtime, as of any class of an extension.
    let cue = catalog
        .owner("CueNotify")
        .is_some_and(|held| held.creatable);
    if !cue {
        return Err("the engine does not say it can make a CueNotify".into());
    }
    let mut fixture = driver::driver(Fixture::new(0x2AB)?, &catalog)?;
    slash::slash(&mut fixture)?;
    slash::guard(&mut fixture)?;
    slash::tap(&mut fixture)?;
    let authoring = slash::tables(&fixture.authoring, "Slash", &["Guard", "Tap"])?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    Ok(compile(&input)?)
}

fn game() -> Made<PathBuf> {
    let generated = generated()?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    lint::clean(&repository.join("target/game-store-debug"))?;
    let project = repository.join(["target/game-project-", NAME].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    Ok(project)
}

/// What a Release build leaves out must not leave the abilities with something unused.
#[test]
#[ignore = "builds a Release library: run it when what is written for an ability changes"]
fn the_abilities_build_for_release() -> Outcome {
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store"))?;
    store.build(&generated()?, Profile::Release, &AtomicBool::new(false))?;
    Ok(())
}

#[test]
fn an_ability_graph_runs_waits_is_restored_and_is_cancelled() -> Outcome {
    let project = game()?;
    // A tenth of a second of the game per frame, so the delays are exact.
    let args = ["--fixed-fps", "10", "--quit-after", "100"];
    let run = project::Running::start(&project, "engine.log", &args)?;
    let said = run.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{said}");
    let printed: Vec<&str> = said.lines().filter(|line| SAID.contains(line)).collect();
    assert_eq!(printed, SAID, "in:\n{said}");
    Ok(())
}
