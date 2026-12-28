//! What warmed ability graphs ask of the allocator of their own library while
//! they activate, wait and resume: a module of the game drives them and reads
//! the counter a Debug build keeps. A graph whose repetitions are a negative
//! number is run beside them.

#[path = "ability_allocations/graphs.rs"]
mod graphs;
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
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use support::{Made, Outcome};

const NAME: &str = "ability-allocations";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"ability_allocations\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Meter\" type=\"Meter\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n";

fn game() -> Made<PathBuf> {
    let project = repository().join(["target/game-project-", NAME].concat());
    launch::clear(&project)?;
    let modules = project.join(MODULES).join("meter");
    fs::create_dir_all(&modules)?;
    fs::write(
        modules.join("mod.rs"),
        include_str!("ability_allocations/meter.rs"),
    )?;
    fs::write(
        modules.join("twin.rs"),
        include_str!("ability_allocations/twin.rs"),
    )?;
    let authoring = graphs::game()?;
    let input = Input::capture(&authoring, |_| None)?;
    let generated = compile(&input)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?.with_project(&project);
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    Ok(project)
}

/// What the line `head` of the engine's output goes on with.
fn after<'s>(said: &'s str, head: &str) -> Made<&'s str> {
    let found = said.lines().find_map(|line| line.strip_prefix(head));
    Ok(found.ok_or_else(|| ["no line ", head, "\n", said].concat())?)
}

/// A graph names its rows by their place, so that what it asks for while it
/// runs is what the core asks for when the same calls are made by hand.
#[test]
fn a_warmed_ability_graph_asks_for_no_more_than_the_core_and_a_negative_repeat_ends() -> Outcome {
    let project = game()?;
    let said = Running::start(&project, "engine.log", &["--quit-after", "10"])?.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{said}");
    for line in ["backwards completed", "handed on", "restored by name"] {
        assert!(said.lines().any(|held| held == line), "{line}:\n{said}");
    }
    let graph = after(&said, "steps of drill: ")?;
    assert_eq!(graph, after(&said, "steps of twin: ")?, "{said}");
    // A text and a list kept across a repetition are shared by the repetitions,
    // and writing them into variables that have their room copies nothing anew.
    let kept = after(&said, "steps of keeping: ")?;
    let repeated: Vec<&str> = kept.split(' ').skip(1).collect();
    assert!(repeated.iter().all(|count| *count == "0"), "{said}");
    Ok(())
}
