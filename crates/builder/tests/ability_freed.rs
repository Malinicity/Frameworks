//! A Debug build tells a debugger that the instance of an ability was freed as
//! soon as it looks, as it does of a node, with no other instance dropped.

#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/abilities/slash.rs"]
#[allow(dead_code, reason = "the graphs of another test")]
mod slash;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use builder::{MODULES, Profile, Store, install};
use compiler::{Input, compile};
use project::{Running, repository};
use std::fs;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Outcome};

const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"ability_freed\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Watch\" type=\"Watch\"]\n\n\
    [node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\".\"]\n\
    attribute_sets = Array[String]([\"AttributeRows\"])\n";

#[test]
fn a_removed_ability_is_told_as_freed() -> Outcome {
    let project = repository().join("target/game-project-ability-freed");
    launch::clear(&project)?;
    let modules = project.join(MODULES);
    fs::create_dir_all(&modules)?;
    fs::write(
        modules.join("watch.rs"),
        include_str!("ability_freed/watch.rs"),
    )?;
    let mut fixture = Fixture::new(0x5AB)?;
    slash::slash(&mut fixture)?;
    let authoring = slash::tables(&fixture.authoring, "Slash", &[])?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?.with_project(&project);
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    let args = ["--fixed-fps", "10", "--quit-after", "20"];
    let said = Running::start(&project, "engine.log", &args)?.finished()?;
    assert!(!said.lines().any(|l| l.starts_with("ERROR:")), "{said}");
    for line in ["activated true [true]", "removed true", "after [false]"] {
        assert!(said.lines().any(|held| held == line), "{line}\n{said}");
    }
    Ok(())
}
