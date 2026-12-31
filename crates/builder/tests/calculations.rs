//! Pure graph functions as the calculation of a change and as the execution of
//! an effect, in the engine. A graph applies the effects of one actor to
//! another and says a line for each number it finds as expected, so the first
//! one that is not stops it.

#[path = "effect_tables/author.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod author;
#[path = "../../compiler/tests/calculations/author.rs"]
mod functions;
#[path = "engine/launch.rs"]
mod launch;
#[path = "engine/lint.rs"]
mod lint;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "calculations/scenario.rs"]
mod scenario;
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

const NAME: &str = "calculations";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"calculations\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n\n\
[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n";
const SAID: &[&str] = &[
    "START",
    "struck by level, both sides and the default",
    "rallied by coefficient and amount",
    "the attack of the source",
    "two stacks taken with the attack the source had",
    "half the mana the target had then",
    "a tag read, a roll drawn and an effect asked for",
    "a faulting function refused it",
    "DONE",
];

fn game() -> Made<PathBuf> {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let mut fixture = Fixture::new(0x6A2)?;
    functions::functions(&mut fixture)?;
    let fixture = Author::driver_of(fixture, &catalog, scenario::body)?;
    let authoring = functions::tables(&fixture.authoring, &functions::Named::default())?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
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

#[test]
fn functions_named_by_the_tables_give_and_write_the_numbers() -> Outcome {
    let project = game()?;
    // A tenth of a second of the game per frame, so the delays are exact.
    let args = ["--fixed-fps", "10", "--quit-after", "60"];
    let run = project::Running::start(&project, "engine.log", &args)?;
    let said = run.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    // Only the function that divides by zero is told of.
    let fault = "ERROR: Frameworks fault ";
    assert!(errors.iter().any(|line| line.starts_with(fault)), "{said}");
    let other: Vec<&&str> = errors
        .iter()
        .filter(|line| !line.starts_with(fault))
        .collect();
    assert!(other.is_empty(), "{other:?}\n{said}");
    let printed: Vec<&str> = said.lines().filter(|line| SAID.contains(line)).collect();
    assert_eq!(printed, SAID, "in:\n{said}");
    Ok(())
}
