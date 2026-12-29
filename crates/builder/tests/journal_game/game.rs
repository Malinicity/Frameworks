//! A game of tables and one driver graph, built, installed and run headless.

use super::author::Author;
use super::launch;
use super::project;
use super::support::{Fixture, Outcome};
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::semantic::Symbols;

/// The root of the scene; a game adds the nodes under it.
pub const ROOT: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n";

/// What one test game is made of.
pub struct Game<'a> {
    pub name: &'a str,
    /// Nodes added to [`ROOT`].
    pub nodes: &'a str,
    /// Text added to `project.godot`.
    pub settings: &'a str,
    /// Other files of the project: name and contents.
    pub files: &'a [(&'a str, &'a str)],
}

/// Run the game and require the graph to say exactly `said`, with no engine error.
pub fn says(
    game: &Game<'_>,
    declare: impl FnOnce(&mut Symbols),
    body: impl FnOnce(&mut Author<'_>) -> Outcome,
    said: &[&str],
) -> Outcome {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, game.name, &ours)?;
    let fixture = Author::driver(Fixture::new(0x10A2)?, &catalog, body)?;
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
    let folder = repository.join(["target/game-project-", game.name].concat());
    launch::clear(&folder)?;
    install(&built.generation, &folder)?;
    let settings = [
        "config_version=5\n\n[application]\nconfig/name=\"journal_game\"\nrun/main_scene=\"res://main.tscn\"\n",
        game.settings,
    ];
    fs::write(folder.join("project.godot"), settings.concat())?;
    fs::write(folder.join("main.tscn"), [ROOT, game.nodes].concat())?;
    for (name, contents) in game.files {
        fs::write(folder.join(name), contents)?;
    }
    let run = project::Running::start(&folder, "engine.log", &["--quit-after", "10"])?;
    let log = run.finished()?;
    let errors: Vec<&str> = log.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{log}");
    let printed: Vec<&str> = log.lines().filter(|line| said.contains(line)).collect();
    assert_eq!(printed, said, "in:\n{log}");
    Ok(())
}
