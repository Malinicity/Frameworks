//! Saved bags, journals and dialogue memories against a game whose content changed. A graph
//! saves them with one build; a build with rows added, reordered and renamed loads them, and
//! a build that lost rows says which and takes nothing.

#[path = "saved_content/author.rs"]
mod author;
#[path = "saved_content/content.rs"]
mod content;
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

use author::{Arg, Author, Value};
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use content::Version;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use visual::catalog::Catalog;
use visual::graph::Pin;

const NAME: &str = "saved-content";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\
bag = NodePath(\"../Bag\")\n\n\
[node name=\"Talk\" type=\"DialogueRunner\" parent=\"Hero\"]\n\
bag = NodePath(\"../Bag\")\n\
journal = NodePath(\"../Journal\")\n";
const RECORDS: [(&str, &str, &str, &str); 3] = [
    ("ItemBag", "save_bytes", "load_bytes", "bag"),
    ("QuestJournal", "save_bytes", "load_bytes", "journal"),
    ("DialogueRunner", "save_memory", "load_memory", "memory"),
];

struct Heroes {
    bag: Value,
    journal: Value,
    talk: Value,
}

fn heroes(author: &mut Author<'_>) -> Made<Heroes> {
    Ok(Heroes {
        bag: author.find("ItemBag", "Hero/Bag")?,
        journal: author.find("QuestJournal", "Hero/Journal")?,
        talk: author.find("DialogueRunner", "Hero/Talk")?,
    })
}

impl Heroes {
    fn of(&self, class: &str) -> Value {
        match class {
            "ItemBag" => self.bag,
            "QuestJournal" => self.journal,
            _ => self.talk,
        }
    }
}

fn path(folder: &Path, record: &str) -> String {
    folder.join(record).to_string_lossy().into_owned()
}

/// Fill the bag, wear the sword, begin the quest, hear the smith out and write the three
/// records to files.
fn save(author: &mut Author<'_>, folder: &Path) -> Outcome {
    let held = heroes(author)?;
    for (item, count) in [("potion", 3), ("herb", 2), ("sword", 1)] {
        let args = [Arg::Name(item), Arg::Count(count)];
        author.run(("ItemBag", "add_item"), held.bag, &args)?;
    }
    let args = [Arg::Count(2), Arg::Names("hand")];
    let worn = author.ask(("ItemBag", "equip_item"), held.bag, &args)?;
    author.truth(worn, "worn")?;
    let fame = [Arg::Name("fame"), Arg::Count(5)];
    author.run(("QuestJournal", "set_level"), held.journal, &fame)?;
    let hunt = [Arg::Name("hunt")];
    author.run(("QuestJournal", "accept_quest"), held.journal, &hunt)?;
    let heard = [Arg::Name("go"), Arg::Count(1)];
    author.run(("QuestJournal", "hear_event"), held.journal, &heard)?;
    let smith = [Arg::Name("smith")];
    author.run(("DialogueRunner", "start_dialogue"), held.talk, &smith)?;
    // The second line is seen, and then the conversation ends.
    for _ in 0..2 {
        author.run(("DialogueRunner", "continue_dialogue"), held.talk, &[])?;
    }
    for (class, saving, _, record) in RECORDS {
        let bytes = author.ask((class, saving), held.of(class), &[])?;
        let to = [Arg::Text(path(folder, record)), Arg::Count(2)];
        let file = author.stat(("FileAccess", "open"), &to)?;
        author.run(("FileAccess", "store_buffer"), file, &[Arg::Wire(bytes)])?;
        author.run(("FileAccess", "close"), file, &[])?;
    }
    author.says("SAVED")
}

/// Load the record of `class` and go on only when the answer is `taken`.
fn load(
    author: &mut Author<'_>,
    held: &Heroes,
    folder: &Path,
    (class, loading, record): (&str, &str, &str),
    taken: bool,
) -> Outcome {
    let from = [Arg::Text(path(folder, record))];
    let bytes = author.stat(("FileAccess", "get_file_as_bytes"), &from)?;
    let said = author.ask((class, loading), held.of(class), &[Arg::Wire(bytes)])?;
    let (way, words) = if taken {
        (Pin::True, "loaded")
    } else {
        (Pin::False, "refused")
    };
    author.only(said, way)?;
    author.says(&[record, " ", words].concat())
}

fn counts(author: &mut Author<'_>, held: &Heroes, item: &'static str, count: i64) -> Outcome {
    let found = author.ask(("ItemBag", "count_of"), held.bag, &[Arg::Name(item)])?;
    author.equals(found, count, &[item, " ", &count.to_string()].concat())
}

fn seen(author: &mut Author<'_>, held: &Heroes, beat: i64, way: Pin, words: &str) -> Outcome {
    let args = [Arg::Name("smith"), Arg::Count(beat)];
    let said = author.ask(("DialogueRunner", "has_visited"), held.talk, &args)?;
    author.only(said, way)?;
    author.says(words)
}

/// Rows were added in front of everything saved, and the potion is now a tonic.
fn read_grown(author: &mut Author<'_>, folder: &Path) -> Outcome {
    let held = heroes(author)?;
    for (class, _, loading, record) in RECORDS {
        load(author, &held, folder, (class, loading, record), true)?;
    }
    counts(author, &held, "tonic", 3)?;
    counts(author, &held, "herb", 2)?;
    counts(author, &held, "gem", 0)?;
    let hand = [Arg::Name("hand")];
    let worn = author.ask(("ItemBag", "is_slot_worn"), held.bag, &hand)?;
    author.truth(worn, "sword worn")?;
    let state = author.ask(
        ("QuestJournal", "quest_state"),
        held.journal,
        &[Arg::Name("hunt")],
    )?;
    author.equals(state, 2, "hunt active")?;
    for (objective, count, words) in [(0, 0, "howl 0"), (1, 1, "wolves 1")] {
        let args = [Arg::Name("hunt"), Arg::Count(objective)];
        let found = author.ask(("QuestJournal", "quest_progress"), held.journal, &args)?;
        author.equals(found, count, words)?;
    }
    let fame = [Arg::Name("fame")];
    let level = author.ask(("QuestJournal", "get_level"), held.journal, &fame)?;
    author.equals(level, 5, "fame 5")?;
    seen(author, &held, 0, Pin::False, "new line unseen")?;
    seen(author, &held, 1, Pin::True, "first line seen")?;
    seen(author, &held, 2, Pin::True, "second line seen")?;
    author.says("DONE")
}

/// A row the bag holds, one the journal has progress in and a line that was seen are gone.
fn read_shrunk(author: &mut Author<'_>, folder: &Path) -> Outcome {
    let held = heroes(author)?;
    let [bag, journal, memory] = RECORDS;
    load(author, &held, folder, (bag.0, bag.2, bag.3), false)?;
    counts(author, &held, "tonic", 0)?;
    load(
        author,
        &held,
        folder,
        (journal.0, journal.2, journal.3),
        false,
    )?;
    let hunt = [Arg::Name("hunt")];
    let state = author.ask(("QuestJournal", "quest_state"), held.journal, &hunt)?;
    author.equals(state, 0, "hunt untouched")?;
    load(author, &held, folder, (memory.0, memory.2, memory.3), true)?;
    seen(author, &held, 1, Pin::True, "first line seen")?;
    author.says("DONE")
}

/// The driver's `_ready` for one version of the game.
fn body(author: &mut Author<'_>, version: Version, folder: &Path) -> Outcome {
    author.says("START")?;
    match version {
        Version::First => save(author, folder),
        Version::Grown => read_grown(author, folder),
        Version::Shrunk => read_shrunk(author, folder),
    }
}

fn game(catalog: &Catalog, version: Version, folder: &Path) -> Made<PathBuf> {
    let fixture = Fixture::new(0x5A7E)?;
    let fixture = Author::driver(fixture, catalog, |author| body(author, version, folder))?;
    let authoring = content::declare(&fixture.authoring, version)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(catalog, true)?;
    let generated = compile(&input)?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join(["target/game-project-", NAME, "-", version.name()].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    let settings = [
        "config_version=5\n\n[application]\nconfig/name=\"saved_content\"\nrun/main_scene=\"res://main.tscn\"\n",
    ];
    fs::write(project.join("project.godot"), settings.concat())?;
    fs::write(project.join("main.tscn"), SCENE)?;
    Ok(project)
}

/// Run one version: what the graph said, and everything the engine printed.
fn play(catalog: &Catalog, version: Version, folder: &Path) -> Made<(Vec<String>, String)> {
    let project = game(catalog, version, folder)?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "10"])?;
    let said = run.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{said}");
    let graph = said
        .lines()
        .skip_while(|line| *line != "START")
        .filter(|line| !line.starts_with("WARNING:") && !line.starts_with(' '))
        .map(str::to_owned)
        .collect();
    Ok((graph, said))
}

#[test]
fn saved_games_load_after_rows_are_added_and_refuse_rows_that_are_gone() -> Outcome {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let folder = project::repository().join("target/saved-content-records");
    launch::clear(&folder)?;
    fs::create_dir_all(&folder)?;
    let folder = folder.canonicalize()?;

    let (graph, said) = play(&catalog, Version::First, &folder)?;
    assert_eq!(graph, ["START", "worn", "SAVED"], "{said}");
    for (.., record) in RECORDS {
        assert!(fs::metadata(folder.join(record))?.len() > 0, "{record}");
    }

    let (graph, said) = play(&catalog, Version::Grown, &folder)?;
    let grown = [
        "START",
        "bag loaded",
        "journal loaded",
        "memory loaded",
        "tonic 3",
        "herb 2",
        "gem 0",
        "sword worn",
        "hunt active",
        "howl 0",
        "wolves 1",
        "fame 5",
        "new line unseen",
        "first line seen",
        "second line seen",
        "DONE",
    ];
    assert_eq!(graph, grown, "{said}");
    assert!(!said.contains("WARNING: RPG"), "{said}");

    let (graph, said) = play(&catalog, Version::Shrunk, &folder)?;
    let shrunk = [
        "START",
        "bag refused",
        "tonic 0",
        "journal refused",
        "hunt untouched",
        "memory loaded",
        "first line seen",
        "DONE",
    ];
    assert_eq!(graph, shrunk, "{said}");
    for named in ["item herb", "objective hunt/wolves", "were dropped: 1."] {
        assert!(said.contains(named), "{named}\n{said}");
    }
    Ok(())
}
