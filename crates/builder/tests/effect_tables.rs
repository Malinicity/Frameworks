//! Stacking, immunity, conditions, grants and cues of effects written only as
//! tables, in the engine. A graph applies them to a component and says a line for
//! each thing it finds as expected, so the first thing that is not stops it.

#[path = "effect_tables/author.rs"]
mod author;
#[path = "effect_tables/declare.rs"]
mod declare;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use author::Author;
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};

const NAME: &str = "effect-tables";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"effect_tables\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n";
const SPARK: &str = "[gd_scene format=3]\n\n[node name=\"Spark\" type=\"CueNotify\"]\n";
pub const SAID: &[&str] = &[
    "START",
    "stacked to the limit",
    "overflow applied its effect",
    "refreshed on reapplication",
    "expired",
    "one stack left per turn",
    "count not factored",
    "overflow denied and cleared",
    "immune",
    "cue plays while it lasts",
    "cue gone with it",
    "removed by tag",
    "requirement kept it out",
    "requirement met",
    "forbidden tag kept it out",
    "ability granted",
    "ability taken back",
    "chance of nothing",
    "DONE",
];

fn game() -> Made<PathBuf> {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let fixture = Author::driver(Fixture::new(0x1EF)?, &catalog)?;
    let authoring = declare::tables(&fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join(["target/game-project-", NAME].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    fs::write(project.join("spark.tscn"), SPARK)?;
    Ok(project)
}

#[test]
fn effects_of_the_tables_stack_refuse_and_grant() -> Outcome {
    let project = game()?;
    // A tenth of a second of the game per frame, so the delays are exact.
    let args = ["--fixed-fps", "10", "--quit-after", "120"];
    let run = project::Running::start(&project, "engine.log", &args)?;
    let said = run.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{said}");
    let printed: Vec<&str> = said.lines().filter(|line| SAID.contains(line)).collect();
    assert_eq!(printed, SAID, "in:\n{said}");
    Ok(())
}
