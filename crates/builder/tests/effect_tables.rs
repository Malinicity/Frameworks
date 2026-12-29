//! Stacking, immunity, conditions, grants and cues of effects written only as
//! tables, and what they do to abilities, to stacks of two sources and to
//! periods, in the engine. A graph applies them to a component and says a line
//! for each thing it finds as expected, so the first thing that is not stops it.

#[path = "effect_tables/author.rs"]
mod author;
#[path = "effect_tables/declare.rs"]
mod declare;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "effect_tables/rules.rs"]
mod rules;
#[path = "../../compiler/tests/abilities/slash.rs"]
#[allow(dead_code, reason = "the graphs of another test")]
mod slash;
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
use tables::{seconds, text};
use visual::graph::{AbilityEvent, AbilityNode, Literal, Pin};

const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"effect_tables\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n\n\
[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n";
const SPARK: &str = "[gd_scene format=3]\n\n[node name=\"Spark\" type=\"CueNotify\"]\n";
pub const SAID: &[&str] = &[
    "START",
    "the values of a graph were applied",
    "the values of an ability were applied",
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

/// An ability graph that applies `Timed` to its owner with two numbers.
fn hasten(fixture: &mut Fixture) -> Outcome {
    let (_, function) = slash::class(fixture, "Hasten")?;
    let mut body = slash::Body {
        fixture,
        graph: function.graph,
    };
    let activated = body.node(AbilityNode::On(AbilityEvent::Activated))?;
    let values = [
        text("Timed"),
        Literal::Boolean(false),
        text("Data.Duration"),
        seconds(1.0),
        text("Data.Amount"),
        seconds(3.0),
    ];
    let apply = body.with(AbilityNode::Apply, &values)?;
    body.wire((activated, Pin::Next), (apply, Pin::Enter))
}

/// A game of the tables whose root runs `body`, under `name`.
fn game(name: &str, body: fn(&mut Author<'_>) -> Outcome) -> Made<PathBuf> {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, name, &ours)?;
    let mut fixture = Fixture::new(0x1EF)?;
    hasten(&mut fixture)?;
    rules::waiting(&mut fixture)?;
    let fixture = Author::driver_of(fixture, &catalog, body)?;
    let authoring = declare::tables(&fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    fs::write(project.join("spark.tscn"), SPARK)?;
    Ok(project)
}

/// Run the game at a fixed step and expect exactly the lines `said`, in order.
fn says(project: PathBuf, step: [&str; 2], said: &[&str]) -> Outcome {
    let args = ["--fixed-fps", step[0], "--quit-after", step[1]];
    let run = project::Running::start(&project, "engine.log", &args)?;
    let printed = run.finished()?;
    let errors: Vec<&str> = printed
        .lines()
        .filter(|line| line.starts_with("ERROR:") || line.starts_with("SCRIPT ERROR:"))
        .collect();
    assert!(errors.is_empty(), "{errors:?}\n{printed}");
    let heard: Vec<&str> = printed.lines().filter(|line| said.contains(line)).collect();
    assert_eq!(heard, said, "in:\n{printed}");
    Ok(())
}

#[test]
fn effects_of_the_tables_stack_refuse_and_grant() -> Outcome {
    let project = game("effect-tables", |author| author.body())?;
    // A tenth of a second of the game per frame, so the delays are exact.
    says(project, ["10", "170"], SAID)
}

/// What `BlockAbilities`, `CancelAbilities`, stacks by source and the two
/// policies of a period do to a running game.
#[test]
fn effects_of_the_tables_block_cancel_stack_apart_and_keep_periods() -> Outcome {
    let project = game("effect-rules", rules::body)?;
    // The checks of a period fall a quarter of a second from each of its ticks.
    says(project, ["20", "400"], rules::SAID)
}
