//! A game of tables and one driver graph, built, installed and run headless.

use super::author::Author;
use super::launch;
use super::project;
use super::support::{Fixture, Made, Outcome};
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::semantic::Symbols;

/// The root of the scene, its hero with the component of these attribute sets and a bag,
/// and a foe with a component of the same sets.
fn scene(sets: &str) -> String {
    [
        "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"",
        sets,
        "\"])\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\n\
attribute_sets = Array[String]([\"",
        sets,
        "\"])\n",
    ]
    .concat()
}

/// The tables `declare` adds to the document, and the graph `body` writes.
fn game(
    name: &str,
    declare: impl FnOnce(&mut Symbols),
    body: impl FnOnce(&mut Author<'_>) -> Outcome,
) -> Made<PathBuf> {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, name, &ours)?;
    let fixture = Author::driver(Fixture::new(0x4B17)?, &catalog, body)?;
    let mut data = fixture
        .authoring
        .snapshot()
        .map_err(|error| error.message())?;
    declare(&mut data.symbols);
    // A document names each thing once, and a table is named as its structure.
    for held in &mut data.symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_000_000;
    let authoring = Authoring::restore(&data).map_err(|error| error.message())?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    let settings = "config_version=5\n\n[application]\nconfig/name=\"kit_game\"\nrun/main_scene=\"res://main.tscn\"\n";
    fs::write(project.join("project.godot"), settings)?;
    fs::write(project.join("main.tscn"), scene("AttributeRows"))?;
    Ok(project)
}

/// Run the game and require the graph to say exactly `said`, with no engine error.
pub fn says(
    name: &str,
    declare: impl FnOnce(&mut Symbols),
    body: impl FnOnce(&mut Author<'_>) -> Outcome,
    said: &[&str],
) -> Outcome {
    let project = game(name, declare, body)?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "10"])?;
    let log = run.finished()?;
    let errors: Vec<&str> = log.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{log}");
    let printed: Vec<&str> = log.lines().filter(|line| said.contains(line)).collect();
    assert_eq!(printed, said, "in:\n{log}");
    Ok(())
}
